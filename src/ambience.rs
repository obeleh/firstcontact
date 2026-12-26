//! Low-level environmental beds and occasional positional outdoor cues.
use super::{browser::Browser, directional, volume};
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
    /// The dining-room music at Luigi's Pizza (#498).
    Music,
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
    room: f32,
    shelter: f32,
    next_sample: f32,
    next_cue: f32,
    levels: [f32; 6],
    seed: u32,
    level: Option<Level>,
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Startup, setup).add_systems(Update, update);
}

fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    for (bed, path) in [
        (Bed::Wind, "amb-range-wind.ogg"),
        (Bed::Street, "amb-embassy-street.ogg"),
        (Bed::Room, "amb-embassy-room.ogg"),
        (Bed::Rain, "rain-light.ogg"),
        (Bed::Downpour, "rain-heavy.ogg"),
        (Bed::Music, "amb-restaurant.ogg"),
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
        room: 0.,
        shelter: 0.,
        next_sample: 0.,
        next_cue: 4.,
        levels: [0.; 6],
        seed: getrandom::u32().unwrap_or(71039),
        level: None,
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

/// Where the music at Luigi's Pizza plays from: above the Embassy restaurant's
/// counters (#498).
const TRATTORIA: Vec3 = Vec3::new(-14., 2.2, 16.5);

/// The restaurant music is faint: clear at the tables, a murmur from the
/// street and gone a block away.
fn music_level(level: Level, eye: Vec3, browser_open: bool) -> f32 {
    if browser_open || level != Level::Embassy {
        return 0.;
    }
    0.12 * (1. - eye.distance(TRATTORIA) / 20.).clamp(0., 1.).powi(2)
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
    let eye = player.eye();
    if ambience.level != Some(map.3) {
        ambience.level = Some(map.3);
        ambience.next_sample = 0.;
        ambience.next_cue = 4.;
        ambience.room = 0.;
        for (entity, _, _) in &mut cues {
            commands.entity(entity).despawn();
        }
    }
    let weather = weather_targets(&sky.now, 0., false);
    if map.3 == Level::Embassy || weather.iter().any(|&level| level > 0.) {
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
    let music = music_level(map.3, eye, browser.open);
    let desired = [wind.max(gust), street, room, rain, downpour, music];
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
            Bed::Music => 5,
        };
        sink.set_volume(Volume::Linear(ambience.levels[i] * master.audible()));
    }
    if browser.open || !matches!(map.3, Level::Range | Level::Embassy) {
        for (_, _, sink) in &mut cues {
            if let Some(mut sink) = sink {
                sink.set_volume(Volume::SILENT);
            }
        }
        return;
    }
    let indoor_atten = if map.3 == Level::Embassy {
        1. - ambience.room * 0.78
    } else {
        1.
    };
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
        // Periodic faint wind creak from nearby swaying Embassy trees (#115).
        ambience.next_cue = 9. + 10. * ambience.random();
        let Some(clip) = clips.get(&ambience.creak) else {
            return;
        };
        let trees = map
            .1
            .iter()
            .filter(|(name, pose)| {
                matches!(*name, "fir" | "pine" | "birch")
                    && (4. ..34.).contains(&eye.distance(pose.translation))
            })
            .map(|(_, pose)| pose.translation);
        let mut chosen = None;
        for (i, tree) in trees.enumerate() {
            if ambience.random() * ((i + 1) as f32) < 1. {
                chosen = Some(tree);
            }
        }
        if let Some(tree) = chosen {
            let position = tree + Vec3::Y * 4.5;
            let gain = 0.16;
            let (voice, emitter) = directional::Voice::new(clip.clone(), position, &player, 0.);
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
            *name == "fir" && (8. ..36.).contains(&eye.distance(pose.translation))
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
        let (voice, emitter) = directional::Voice::new(clip.clone(), position, &player, 0.);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embassy_shelter_blends_from_open_avenue_into_hall() {
        let map = Level::Embassy.build();
        let outside = overhead_cover(&map, vec3(3.55, 1.65, -12.));
        let inside = overhead_cover(&map, vec3(3.55, 1.65, -29.));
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
    fn trattoria_music_is_faint_inside_and_fades_out_down_the_street() {
        let map = Level::Embassy.build();
        // It plays from under the restaurant's own roof.
        assert_eq!(overhead_cover(&map, TRATTORIA), 1.);
        assert_eq!(
            super::super::callout::embassy(TRATTORIA - Vec3::Y * 2.2),
            "Luigi's Pizza"
        );
        let level = |x, z| music_level(Level::Embassy, vec3(x, 1.65, z), false);
        let (inside, terrace, street, far) = (
            level(-14., 18.),
            level(-14., 11.2),
            level(-14., 4.),
            level(20., 4.),
        );
        assert!(inside > terrace && terrace > street && street > 0.);
        assert!(inside <= 0.12, "faint beside the room bed: {inside}");
        assert_eq!(far, 0.);
        assert_eq!(music_level(Level::Embassy, TRATTORIA, true), 0.);
        assert_eq!(music_level(Level::Range, TRATTORIA, false), 0.);
    }

    #[test]
    fn outdoor_cues_fall_away_with_distance() {
        assert!(cue_volume(0.20, 9.) > cue_volume(0.20, 30.));
        assert_eq!(cue_volume(0.20, 48.), 0.);
    }
}
