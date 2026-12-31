//! Hand grenade cues. Only the pin is private to the thrower. Cloud
//! positions remain fixed for their lifetime, including in paused replays.
use super::{Controls, RangeAudio, Sound, directional, frag::Grenades, net::GrenadeCue, volume};
use crate::sim::{Player, Range};
use bevy::{
    audio::{AudioSinkPlayback, Volume},
    prelude::*,
};

pub(super) fn pin(c: &mut Controls) {
    let mut click = Sound::distant("reload-out.ogg", c.elapsed, 0., 0.42);
    click.speed = 2.4;
    c.sounds.push(click);
    c.pin = true;
}

pub(super) fn play(c: &mut Controls, eye: Vec3, cue: GrenadeCue) {
    let (source, path, volume, speed) = match cue {
        GrenadeCue::Rocket { .. } | GrenadeCue::RocketHit { .. } => {
            return super::rocket_launcher::sounds(c, eye, cue);
        }
        // Shorten the cloth movement to a sleeve swish at release.
        GrenadeCue::Throw(pos) => (pos, "stand.ogg", 0.19, 1.85),
        GrenadeCue::Bounce(pos) => {
            // Cues carry positions only. Match nearby contacts in flight time
            // so the physics, rather than a recorded delay, drives the rebound.
            let rebound = c.last_grenade_contact.is_some_and(|(at, previous)| {
                let dt = c.elapsed - at;
                (0.03..=0.65).contains(&dt) && previous.distance(pos) <= 0.3 + 9.0 * dt
            });
            c.last_grenade_contact = Some((c.elapsed, pos));
            let clip = if rebound {
                "grenade-rebound.ogg"
            } else {
                "grenade-land.ogg"
            };
            (pos, clip, 0.32, 1.0)
        }
        GrenadeCue::Ignite(pos) => (pos, "grit.ogg", 0.85, 1.45),
    };
    let distance = source.distance(eye);
    let mut sound = Sound::distant(path, c.elapsed, distance, volume / (1. + distance / 9.));
    sound.speed = speed;
    sound.source = Some(source);
    c.sounds.push(sound);
}

#[derive(Component)]
pub(super) struct Hiss(Vec3);

/// One directional loop per smoke source. Match by position rather than
/// list index so removing one cloud never moves another one's audio.
#[allow(clippy::too_many_arguments)]
pub(super) fn sync(
    mut commands: Commands,
    grenades: Res<Grenades>,
    player: Res<Player>,
    c: Res<Controls>,
    map: Res<Range>,
    audio: Res<RangeAudio>,
    clips: Res<Assets<AudioSource>>,
    mut voices: ResMut<Assets<directional::Voice>>,
    master: Res<volume::MasterVolume>,
    mut loops: Query<(Entity, &Hiss, Option<&mut AudioSink>)>,
) {
    let listener = c.listener.as_ref().unwrap_or(&player);
    let gain = |pos: Vec3| Volume::Linear(0.65 / (1. + listener.eye().distance(pos) / 5.));
    for (entity, hiss, sink) in &mut loops {
        if !grenades.smokes.iter().any(|cloud| cloud.pos == hiss.0) {
            commands.entity(entity).despawn();
        } else if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(master.audible() * gain(hiss.0).to_linear()));
        }
    }
    for (i, cloud) in grenades.smokes.iter().enumerate() {
        let pos = cloud.pos;
        if loops.iter().any(|(_, h, _)| h.0 == pos)
            || grenades.smokes[..i].iter().any(|s| s.pos == pos)
        {
            continue;
        }
        let Some(clip) = clips.get(&audio.0["amb-range-wind.ogg"]) else {
            continue;
        };
        let (voice, emitter) = directional::Voice::new(
            clip.clone(),
            pos,
            listener,
            directional::occlusion(&map, listener.eye(), pos),
        );
        commands.spawn((
            Hiss(pos),
            emitter,
            AudioPlayer(voices.add(voice)),
            PlaybackSettings::LOOP
                .with_volume(gain(pos))
                .with_speed(3.5),
        ));
    }
}

#[test]
fn smoke_voices_follow_cloud_lifetimes_without_stacking() {
    use crate::sim::Smoke;
    let mut app = App::new();
    let mut clips = Assets::<AudioSource>::default();
    let wind = clips.add(AudioSource {
        bytes: std::sync::Arc::from(&include_bytes!("../assets/amb-range-wind.ogg")[..]),
    });
    app.insert_resource(RangeAudio([("amb-range-wind.ogg", wind)].into()))
        .insert_resource(clips)
        .init_resource::<Assets<directional::Voice>>()
        .init_resource::<Controls>()
        .init_resource::<Player>()
        .init_resource::<Range>()
        .init_resource::<volume::MasterVolume>()
        .init_resource::<Grenades>()
        .add_systems(Update, sync);
    let mut voices = app.world_mut().query::<&Hiss>();
    for sources in [vec![Vec3::X, Vec3::Z], vec![Vec3::Z], vec![]] {
        app.world_mut().resource_mut::<Grenades>().smokes =
            sources.iter().copied().map(Smoke::new).collect();
        app.update();
        app.update();
        let actual: Vec<_> = voices.iter(app.world()).map(|h| h.0).collect();
        assert_eq!(actual, sources);
    }
}

#[test]
fn thrower_and_nearby_listener_hear_one_sleeve_swish_from_the_hand() {
    let hand = Vec3::new(4., 1.4, 6.);
    let hear = |eye| {
        let mut c = Controls::default();
        play(&mut c, eye, GrenadeCue::Throw(hand));
        assert_eq!(c.sounds.len(), 1);
        let cue = c.sounds.pop().unwrap();
        assert_eq!(cue.source, Some(hand));
        assert_eq!(cue.path, "stand.ogg");
        assert_eq!(cue.speed, 1.85);
        cue
    };
    let local = hear(hand + Vec3::Y * 0.2);
    let nearby = hear(hand + Vec3::X * 6.);
    assert!(nearby.at > local.at);
    assert!(nearby.volume > 0. && nearby.volume < local.volume);
}

#[test]
fn separate_contacts_drive_the_rebound() {
    let mut c = Controls::default();
    for (time, x, expected) in [
        (0., 0., "grenade-land.ogg"),
        (0.22, 1., "grenade-rebound.ogg"),
        (0.4, 8., "grenade-land.ogg"),
        (1.5, 8., "grenade-land.ogg"),
    ] {
        c.elapsed = time;
        play(&mut c, Vec3::ZERO, GrenadeCue::Bounce(Vec3::X * x));
        assert_eq!(c.sounds.pop().unwrap().path, expected);
        assert!(c.sounds.is_empty());
    }
}
