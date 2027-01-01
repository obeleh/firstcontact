//! Low-level environmental beds and occasional positional outdoor cues.
use super::{browser::Browser, directional, scene::Waterwheel, volume};
use crate::sim::{Level, Player, Range};
use crate::weather::Atmosphere;
use bevy::{
    audio::{AudioSink, AudioSinkPlayback, Volume},
    prelude::*,
};

#[derive(Component)]
enum Bed {
    Wind,
    Street,
    Room,
    /// Weather (#491): a drizzle and a downpour.
    Rain,
    Downpour,
    Desert,
    ShelteredRain,
}

#[derive(Component)]
struct OutdoorCue {
    position: Vec3,
    gain: f32,
}

#[derive(Resource)]
struct Ambience {
    cues: [Handle<AudioSource>; 3],
    creak: Handle<AudioSource>,
    wheel_splash: [Handle<AudioSource>; 2],
    room: f32,
    shelter: f32,
    next_sample: f32,
    next_cue: f32,
    levels: [f32; 7],
    seed: u32,
    level: Option<(Level, Option<[u8; 32]>)>,
    water: Handle<AudioSource>,
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Startup, setup)
        .add_systems(Update, (update, waterwheel_cues, running_water));
}

fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    for (bed, path) in [
        (Bed::Wind, "amb-range-wind.ogg"),
        (Bed::Street, "amb-embassy-street.ogg"),
        (Bed::Room, "amb-embassy-room.ogg"),
        (Bed::Rain, "rain-light.ogg"),
        (Bed::Desert, "amb-desert.ogg"),
        (Bed::ShelteredRain, "rain-shelter.ogg"),
        (Bed::Downpour, "rain-heavy.ogg"),
    ] {
        commands.spawn((
            bed,
            AudioPlayer::new(assets.load(path)),
            PlaybackSettings::LOOP.with_volume(Volume::SILENT),
        ));
    }
    commands.insert_resource(Ambience {
        cues: [
            assets.load("amb-range-bird-a.ogg"),
            assets.load("amb-range-bird-b.ogg"),
            assets.load("amb-range-rustle.ogg"),
        ],
        creak: assets.load("amb-tree-creak.ogg"),
        wheel_splash: [assets.load("plunge0.ogg"), assets.load("plunge1.ogg")],
        room: 0.,
        shelter: 0.,
        next_sample: 0.,
        next_cue: 4.,
        levels: [0.; 7],
        seed: getrandom::u32().unwrap_or(71039),
        level: None,
        water: assets.load("amb-water.ogg"),
    });
}

fn overhead_cover(map: &Range, eye: Vec3) -> f32 {
    // Neighbouring samples make the blend begin before crossing a roof edge.
    let covered = [Vec3::ZERO, Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z]
        .into_iter()
        .filter(|&offset| {
            map.ray(eye + offset * 1.65, Vec3::Y, 8.)
                .is_some_and(|hit| {
                    hit.normal.y < -0.5 && matches!(hit.name, "roof" | "stone" | "wood" | "brick")
                })
        })
        .count();
    covered as f32 / 5.
}

fn cue_volume(gain: f32, distance: f32) -> f32 {
    gain * (1. - distance / 48.).clamp(0., 1.).powi(2)
}

fn targets(level: Level, room: f32, browser_open: bool) -> [f32; 3] {
    if browser_open {
        return [0.; 3];
    }
    match level {
        Level::Range => [0.30, 0., 0.],
        Level::Embassy => [0., (1. - room) * 0.36, room * 0.30],
        _ => [0.; 3],
    }
}

/// Wind, drizzle and downpour levels for the admin's weather (#491). A
/// roof muffles the rain more than the wind.
fn weather_targets(sky: &Atmosphere, room: f32, browser_open: bool) -> [f32; 3] {
    if browser_open {
        return [0.; 3];
    }
    [
        sky.wind * (1. - 0.6 * room),
        sky.rain_bed * (1. - 0.75 * room),
        sky.downpour * (1. - 0.7 * room),
    ]
}

impl Ambience {
    fn random(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 8) as f32 / (1 << 24) as f32
    }
}

#[allow(clippy::too_many_arguments)]
fn update(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<Range>,
    player: Res<Player>,
    controls: Res<super::Controls>,
    browser: Res<Browser>,
    sky: Res<super::atmosphere::Sky>,
    mut ambience: ResMut<Ambience>,
    clips: Res<Assets<AudioSource>>,
    mut voices: ResMut<Assets<directional::Voice>>,
    master: Res<volume::MasterVolume>,
    mut beds: Query<(&Bed, &mut AudioSink), Without<OutdoorCue>>,
    mut cues: Query<(Entity, &OutdoorCue, Option<&mut AudioSink>)>,
) {
    let dt = time.delta_secs();
    let listener = controls.listener.as_ref().unwrap_or(&player);
    let eye = listener.eye();
    if ambience.level != Some((map.3, map.4)) {
        ambience.level = Some((map.3, map.4));
        ambience.shelter = 0.;
        ambience.next_sample = 0.;
        ambience.next_cue = 4.;
        ambience.room = 0.;
        for (entity, _, _) in &mut cues {
            commands.entity(entity).despawn();
        }
    }
    {
        ambience.next_sample -= dt;
        if ambience.next_sample <= 0. {
            ambience.shelter = overhead_cover(&map, eye);
            ambience.next_sample = 0.14;
        }
        let mix = 1. - (-3.5 * dt).exp();
        ambience.room = ambience.room.lerp(ambience.shelter, mix);
    }
    let [wind, street, room] = targets(map.3, ambience.room, browser.open);
    let [gust, rain, downpour] = weather_targets(&sky.now, ambience.room, browser.open);
    let outside = 1. - ambience.room * 0.78;
    let (breeze, town, desert) = if browser.open {
        (0., 0., 0.)
    } else {
        match map.5.name.as_str() {
            "oasis" => (0., 0., 0.33),
            "waldau" => (0.15, 0.19, 0.),
            "castle" | "temple" => (0.23, 0., 0.),
            "kestrel-pass" | "the-country" => (0.32, 0., 0.),
            _ => (0., 0., 0.),
        }
    };
    let covered = ambience.room;
    let desired = [
        wind.max(breeze * outside).max(gust),
        street + town * outside,
        room,
        rain * (1. - covered),
        downpour * (1. - covered),
        desert * outside,
        (rain + downpour) * covered,
    ];
    let mix = 1. - (-4.2 * dt).exp();
    for (gain, target) in ambience.levels.iter_mut().zip(desired) {
        *gain = gain.lerp(target, mix);
    }
    for (bed, mut sink) in &mut beds {
        let i = match bed {
            Bed::Wind => 0,
            Bed::Street => 1,
            Bed::Room => 2,
            Bed::Rain => 3,
            Bed::Downpour => 4,
            Bed::Desert => 5,
            Bed::ShelteredRain => 6,
        };
        sink.set_volume(Volume::Linear(ambience.levels[i] * master.audible()));
    }
    let outdoor = matches!(map.3, Level::Range | Level::Embassy) || breeze > 0.;
    if browser.open || !outdoor {
        for (_, _, sink) in &mut cues {
            if let Some(mut sink) = sink {
                sink.set_volume(Volume::SILENT);
            }
        }
        return;
    }
    let indoor_atten = outside;
    for (_, cue, sink) in &mut cues {
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(
                cue_volume(cue.gain, eye.distance(cue.position)) * indoor_atten * master.audible(),
            ));
        }
    }
    ambience.next_cue -= dt;
    if ambience.next_cue > 0. {
        return;
    }
    if map.3 == Level::Embassy {
        // Keep birds off the street loop so they move between distant trees
        // and never repeat in sync with traffic. Keep nearby tree creaks (#115).
        ambience.next_cue = 12. + 12. * ambience.random();
        let bird = ambience.room < 0.5 && sky.now.rain == 0. && ambience.random() < 0.65;
        let (handle, distances, height, gain) = if bird {
            let index = usize::from(ambience.random() < 0.5);
            (&ambience.cues[index], 14. ..32., 6., 0.19)
        } else {
            (&ambience.creak, 4. ..34., 4.5, 0.16)
        };
        let Some(clip) = clips.get(handle) else {
            return;
        };
        let trees = map
            .1
            .iter()
            .filter(|(name, pose)| {
                matches!(*name, "fir" | "pine" | "birch" | "linden")
                    && distances.contains(&eye.distance(pose.translation))
            })
            .map(|(_, pose)| pose.translation);
        let mut chosen = None;
        for (i, tree) in trees.enumerate() {
            if ambience.random() * ((i + 1) as f32) < 1. {
                chosen = Some(tree);
            }
        }
        if let Some(tree) = chosen {
            let position = tree + Vec3::Y * height;
            let (voice, emitter) = directional::Voice::new(clip.clone(), position, listener, 0.);
            commands.spawn((
                AudioPlayer(voices.add(voice)),
                PlaybackSettings::DESPAWN
                    .with_speed(0.86 + ambience.random() * 0.24)
                    .with_volume(Volume::Linear(
                        cue_volume(gain, eye.distance(position)) * indoor_atten * master.audible(),
                    )),
                emitter,
                OutdoorCue { position, gain },
            ));
        }
        return;
    }
    ambience.next_cue = 7. + 13. * ambience.random();
    let index = (ambience.random() * ambience.cues.len() as f32) as usize;
    let Some(clip) = clips.get(&ambience.cues[index]) else {
        return;
    };
    let trees = map
        .1
        .iter()
        .filter(|(name, pose)| {
            matches!(*name, "fir" | "pine" | "birch" | "tree" | "oak")
                && (8. ..36.).contains(&eye.distance(pose.translation))
        })
        .map(|(_, pose)| pose.translation);
    // Reservoir sampling gives nearby trees equal weight without allocating.
    let mut chosen = None;
    for (i, tree) in trees.enumerate() {
        if ambience.random() * ((i + 1) as f32) < 1. {
            chosen = Some(tree);
        }
    }
    if let Some(tree) = chosen {
        let position = tree + Vec3::Y * if index == 2 { 2. } else { 6. };
        let gain = if index == 2 { 0.28 } else { 0.20 };
        let (voice, emitter) = directional::Voice::new(clip.clone(), position, listener, 0.);
        commands.spawn((
            AudioPlayer(voices.add(voice)),
            PlaybackSettings::DESPAWN
                .with_speed(0.94 + ambience.random() * 0.12)
                .with_volume(Volume::Linear(cue_volume(gain, eye.distance(position)))),
            emitter,
            OutdoorCue { position, gain },
        ));
    }
}

#[derive(Component)]
struct RunningWater;

/// One loop for the nearest fountain or stretch of the Country creek.
/// The creek consists of many adjoining collision boxes.
fn water_source(map: &Range, eye: Vec3) -> Option<Vec3> {
    let fountains = map.5.fountains.iter().map(|f| Vec3::from(f.surface));
    let creek = (map.5.name == "the-country")
        .then_some(&map.0)
        .into_iter()
        .flatten()
        .filter(|s| s.name == "water")
        .map(|s| s.pose.translation);
    fountains
        .chain(creek)
        .filter(|p| eye.distance_squared(*p) < 24. * 24.)
        .min_by(|a, b| {
            eye.distance_squared(*a)
                .total_cmp(&eye.distance_squared(*b))
        })
}

#[allow(clippy::too_many_arguments)]
fn running_water(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<Range>,
    player: Res<Player>,
    controls: Res<super::Controls>,
    browser: Res<Browser>,
    master: Res<volume::MasterVolume>,
    ambience: Res<Ambience>,
    clips: Res<Assets<AudioSource>>,
    mut voices: ResMut<Assets<directional::Voice>>,
    mut next: Local<f32>,
    mut playing: Query<
        (Entity, &mut directional::Emitter, Option<&mut AudioSink>),
        With<RunningWater>,
    >,
) {
    *next -= time.delta_secs();
    if *next > 0. && !browser.open {
        return;
    }
    *next = 0.14;
    let listener = controls.listener.as_ref().unwrap_or(&player);
    let eye = listener.eye();
    let Some(pos) = water_source(&map, eye).filter(|_| !browser.open) else {
        for (entity, _, _) in &mut playing {
            commands.entity(entity).despawn();
        }
        return;
    };
    let gain = 0.42 * (1. - eye.distance(pos) / 24.).powi(2);
    if let Ok((_, mut emitter, sink)) = playing.single_mut() {
        emitter.source = pos;
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(gain * master.audible()));
        }
    } else if let Some(clip) = clips.get(&ambience.water) {
        let (mut voice, emitter) = directional::Voice::new(clip.clone(), pos, listener, 0.);
        voice.looped = true;
        commands.spawn((
            RunningWater,
            emitter,
            AudioPlayer(voices.add(voice)),
            PlaybackSettings::ONCE.with_volume(Volume::Linear(gain)),
        ));
    }
}

/// Paddle splashes and occasional bearing creaks follow the wheel's
/// animation phase. Each voice uses the normal directional ambience mixer.
#[allow(clippy::too_many_arguments)]
fn waterwheel_cues(
    mut commands: Commands,
    time: Res<Time>,
    player: Res<Player>,
    controls: Res<super::Controls>,
    browser: Res<Browser>,
    master: Res<volume::MasterVolume>,
    ambience: Res<Ambience>,
    clips: Res<Assets<AudioSource>>,
    mut voices: ResMut<Assets<directional::Voice>>,
    wheels: Query<(Entity, &Waterwheel)>,
    mut last: Local<Option<(Entity, u64)>>,
) {
    let listener = controls.listener.as_ref().unwrap_or(&player);
    let Some((entity, wheel)) = wheels.iter().next() else {
        *last = None;
        return;
    };
    let bucket = wheel.bucket(time.elapsed_secs_f64());
    let previous = last.replace((entity, bucket));
    if browser.open
        || !previous.is_some_and(|(previous, index)| previous == entity && index != bucket)
    {
        return;
    }
    let mut play = |source: &Handle<AudioSource>, position, gain, speed| {
        let volume = cue_volume(gain, listener.eye().distance(position)) * master.audible();
        if volume <= 0. {
            return;
        }
        let Some(clip) = clips.get(source) else {
            return;
        };
        let (voice, emitter) = directional::Voice::new(clip.clone(), position, listener, 0.);
        commands.entity(entity).with_child((
            AudioPlayer(voices.add(voice)),
            PlaybackSettings::DESPAWN
                .with_speed(speed)
                .with_volume(Volume::Linear(volume)),
            emitter,
            OutdoorCue { position, gain },
        ));
    };
    play(
        &ambience.wheel_splash[bucket as usize % 2],
        wheel.pivot - Vec3::Y * (wheel.radius - 0.27) + Vec3::Z * 0.55,
        0.25,
        [1.09, 1.23, 1.16][bucket as usize % 3],
    );
    if bucket.is_multiple_of(5) {
        play(
            &ambience.creak,
            wheel.pivot + Vec3::X * 0.55,
            0.31,
            [0.83, 0.97, 0.90][bucket as usize % 3],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_nearby_running_water_plays() {
        let map = Level::Embassy.build();
        let pos = Vec3::from(map.5.fountains[0].surface);
        assert_eq!(water_source(&map, pos + Vec3::Y), Some(pos));
        assert_eq!(water_source(&map, pos + Vec3::Y * 25.), None);
    }

    #[test]
    fn embassy_shelter_blends_from_open_avenue_into_hall() {
        let map = Level::Embassy.build();
        let outside = overhead_cover(&map, vec3(10.55, 1.65, -12.));
        let inside = overhead_cover(&map, vec3(10.55, 1.65, -29.));
        assert_eq!(outside, 0.);
        assert_eq!(inside, 1.);
        assert_eq!(targets(Level::Embassy, outside, false), [0., 0.36, 0.]);
        assert_eq!(targets(Level::Embassy, inside, false), [0., 0., 0.30]);
        assert_eq!(targets(Level::Range, inside, true), [0.; 3]);
    }

    #[test]
    fn rain_and_wind_beds_follow_the_weather_and_a_roof_muffles_them() {
        use crate::weather::{Environment, Weather};
        let at = |weather| {
            Atmosphere::new(
                None,
                Environment {
                    weather,
                    ..default()
                },
            )
        };
        assert_eq!(weather_targets(&at(Weather::Clear), 0., false), [0.; 3]);
        let [_, drizzle, _] = weather_targets(&at(Weather::Drizzle), 0., false);
        let [storm_wind, _, storm_rain] = weather_targets(&at(Weather::Storm), 0., false);
        let [indoor_wind, _, indoor_rain] = weather_targets(&at(Weather::Storm), 1., false);
        assert!(drizzle > 0. && storm_rain > 0. && storm_wind > 0.);
        assert!(indoor_rain < 0.35 * storm_rain && indoor_wind < storm_wind);
        assert_eq!(weather_targets(&at(Weather::Storm), 0., true), [0.; 3]);
    }

    #[test]
    fn embassy_trees_have_wind_creak_sources_and_fall_off_with_distance() {
        let map = Level::Embassy.build();
        let tree_count = map
            .1
            .iter()
            .filter(|(name, _)| matches!(*name, "fir" | "pine" | "birch"))
            .count();
        assert!(
            tree_count > 0,
            "Embassy must contain trees for wind sway & creak"
        );
        assert!(cue_volume(0.16, 10.) > cue_volume(0.16, 30.));
        assert_eq!(cue_volume(0.16, 50.), 0.);
    }

    #[test]
    fn outdoor_cues_fall_away_with_distance() {
        assert!(cue_volume(0.20, 9.) > cue_volume(0.20, 30.));
        assert_eq!(cue_volume(0.20, 48.), 0.);
    }
}
