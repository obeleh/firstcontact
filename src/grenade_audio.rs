//! Hand grenade cues. Only the pin is private to the thrower. Cloud
//! positions remain fixed for their lifetime, including in paused replays.
use super::{Controls, RangeAudio, Sound, directional, frag::Grenades, net::GrenadeCue, volume};
use crate::sim::{Player, Range};
use bevy::{
    audio::{AudioSinkPlayback, Volume},
    prelude::*,
};

pub(super) fn pin(c: &mut Controls) {
    let click = Sound::distant("grenade-pin.ogg", c.elapsed, 0., 0.55);
    c.sounds.push(click);
    c.pin = true;
}

pub(super) fn play(c: &mut Controls, map: &Range, eye: Vec3, cue: GrenadeCue) {
    let (source, path, volume, speed) = match cue {
        GrenadeCue::Rocket { .. } | GrenadeCue::RocketHit { .. } => {
            return super::rocket_launcher::sounds(c, eye, cue);
        }
        GrenadeCue::Throw(pos) => (pos, "grenade-spoon.ogg", 0.55, 1.0),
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
            use crate::sim::material::Base;
            // Bounce sends the point of contact, including vertical faces.
            let contact = [Vec3::X, Vec3::Y, Vec3::Z]
                .into_iter()
                .flat_map(|axis| [axis, -axis])
                .filter_map(|dir| map.ray(pos - dir * 0.08, dir, 0.09))
                .min_by(|a, b| {
                    a.point
                        .distance_squared(pos)
                        .total_cmp(&b.point.distance_squared(pos))
                });
            let clip = match contact.map(|h| h.material.face()) {
                Some(Base::Steel) => "grenade-steel.ogg",
                Some(Base::Wood) => "grenade-wood.ogg",
                Some(Base::Turf | Base::Earth) => "grenade-soil.ogg",
                _ => clip,
            };
            if rebound {
                (pos, clip, 0.48, 1.08)
            } else if clip == "grenade-land.ogg" {
                (pos, clip, 0.32, 1.)
            } else {
                (pos, clip, 0.68, 1.)
            }
        }
        GrenadeCue::Ignite(pos) => (pos, "smoke-pop.ogg", 0.85, 1.),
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
    let gain = |cloud: &crate::sim::Smoke| {
        Volume::Linear(
            0.65 * cloud.strength()
                / ((1. + cloud.age * 0.09) * (1. + listener.eye().distance(cloud.pos) / 5.)),
        )
    };
    for (entity, hiss, sink) in &mut loops {
        let Some(cloud) = grenades.smokes.iter().find(|cloud| cloud.pos == hiss.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(master.audible() * gain(cloud).to_linear()));
        }
    }
    for (i, cloud) in grenades.smokes.iter().enumerate() {
        let pos = cloud.pos;
        if loops.iter().any(|(_, h, _)| h.0 == pos)
            || grenades.smokes[..i].iter().any(|s| s.pos == pos)
        {
            continue;
        }
        let Some(clip) = clips.get(&audio.0["smoke-hiss.ogg"]) else {
            continue;
        };
        let (mut voice, emitter) = directional::Voice::routed(
            clip.clone(),
            pos,
            listener,
            directional::route(&map, listener.eye(), pos),
        );
        voice.looped = true;
        commands.spawn((
            Hiss(pos),
            emitter,
            AudioPlayer(voices.add(voice)),
            PlaybackSettings::ONCE.with_volume(gain(cloud)),
        ));
    }
}

#[test]
fn smoke_voices_follow_cloud_lifetimes_without_stacking() {
    use crate::sim::Smoke;
    let mut app = App::new();
    let mut clips = Assets::<AudioSource>::default();
    let wind = clips.add(AudioSource {
        bytes: std::sync::Arc::from(&include_bytes!("../assets/smoke-hiss.ogg")[..]),
    });
    app.insert_resource(RangeAudio([("smoke-hiss.ogg", wind)].into()))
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
fn thrower_and_nearby_listener_hear_one_spoon_release_from_the_hand() {
    let hand = Vec3::new(4., 1.4, 6.);
    let hear = |eye| {
        let mut c = Controls::default();
        play(&mut c, &Range::default(), eye, GrenadeCue::Throw(hand));
        assert_eq!(c.sounds.len(), 1);
        let cue = c.sounds.pop().unwrap();
        assert_eq!(cue.source, Some(hand));
        assert_eq!(cue.path, "grenade-spoon.ogg");
        assert_eq!(cue.speed, 1.0);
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
        play(
            &mut c,
            &Range::default(),
            Vec3::ZERO,
            GrenadeCue::Bounce(Vec3::X * x),
        );
        assert_eq!(c.sounds.pop().unwrap().path, expected);
        assert!(c.sounds.is_empty());
    }
}

#[test]
fn bounce_on_a_steel_wall_uses_the_contact_face() {
    let mut map = Range::default();
    map.block("metal", vec3(0.5, 2., 0.), vec3(1., 4., 5.), 0);
    let mut c = Controls::default();
    play(&mut c, &map, Vec3::NEG_X, GrenadeCue::Bounce(Vec3::Y * 2.));
    assert_eq!(c.sounds[0].path, "grenade-steel.ogg");
}
