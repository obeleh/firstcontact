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
}

pub(super) fn play(c: &mut Controls, eye: Vec3, cue: GrenadeCue) {
    let (source, path, volume, speed) = match cue {
        // Shorten the cloth movement to a sleeve swish at release.
        GrenadeCue::Throw(pos) => (pos, "stand.ogg", 0.19, 1.85),
        GrenadeCue::Bounce(pos) => (pos, "metal.ogg", 0.32, 1.05),
        GrenadeCue::Ignite(pos) => (pos, "grit.ogg", 0.85, 1.45),
    };
    let distance = source.distance(eye);
    let mut sound = Sound::distant(path, c.elapsed, distance, volume / (1. + distance / 9.));
    sound.speed = speed;
    // Keep the landing knock short as the lower pitch stretches the clip.
    sound.damp_metal = matches!(cue, GrenadeCue::Bounce(_));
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
