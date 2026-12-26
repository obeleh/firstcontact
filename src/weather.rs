//! Time of day and weather presets an admin sets on a live server (#491).
//!
//! The server keeps one [`Environment`] and sends it to every client,
//! late joiners included. A client turns it into an [`Atmosphere`] with the
//! map's own lighting as the base: `Default` keeps the map's value, and any
//! other preset replaces or scales it. A change applies at once, with no
//! transition; only the ambient sound beds crossfade.
use crate::sim::maps::MapEnvironment;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeOfDay {
    #[default]
    Default,
    Dawn,
    Day,
    Night,
    Sunset,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Weather {
    #[default]
    Default,
    Clear,
    Clouded,
    Drizzle,
    Rain,
    LightFog,
    DenseFog,
    Storm,
    Snow,
}

/// What the server sends: the admin's time of day and weather.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Environment {
    pub time: TimeOfDay,
    pub weather: Weather,
}

impl TimeOfDay {
    pub const ALL: [Self; 5] = [
        Self::Default,
        Self::Dawn,
        Self::Day,
        Self::Sunset,
        Self::Night,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Dawn => "Dawn",
            Self::Day => "Day",
            Self::Night => "Night",
            Self::Sunset => "Sunset",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|t| t.label().eq_ignore_ascii_case(word))
    }
}

impl Weather {
    pub const ALL: [Self; 9] = [
        Self::Default,
        Self::Clear,
        Self::Clouded,
        Self::Drizzle,
        Self::Rain,
        Self::LightFog,
        Self::DenseFog,
        Self::Storm,
        Self::Snow,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Clear => "Clear",
            Self::Clouded => "Clouded",
            Self::Drizzle => "Drizzle",
            Self::Rain => "Rain",
            Self::LightFog => "Light Fog",
            Self::DenseFog => "Dense Fog",
            Self::Storm => "Storm",
            Self::Snow => "Snow",
        }
    }

    /// The command word: the label without spaces, so `lightfog`.
    pub fn slug(self) -> String {
        self.label().replace(' ', "").to_ascii_lowercase()
    }

    /// Accepts the label in any case, with or without its space or a dash.
    pub fn parse(word: &str) -> Option<Self> {
        let word: String = word
            .chars()
            .filter(|c| !matches!(c, ' ' | '-' | '_'))
            .collect();
        Self::ALL
            .into_iter()
            .find(|w| w.slug().eq_ignore_ascii_case(&word))
    }
}

/// The map lighting the game uses when a map sets none.
pub const FOG_COLOR: u32 = 0xc7d2d7;
pub const FOG_START: f32 = 55.;
pub const FOG_END: f32 = 380.;
pub const SUN_DIRECTION: [f32; 3] = [8., 6., 3.];
pub const SUN_ILLUMINANCE: f32 = 76500.;
pub const SUN_COLOR: u32 = 0xffefd9;
pub const AMBIENT_BRIGHTNESS: f32 = 5300.;

/// Concrete lighting, fog, sky, rain and sound for one map and environment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Atmosphere {
    pub fog_color: [f32; 3],
    pub fog_start: f32,
    pub fog_end: f32,
    /// Where the sun or moon light comes from, not normalized.
    pub sun_direction: [f32; 3],
    pub sun_illuminance: f32,
    pub sun_color: [f32; 3],
    pub ambient_brightness: f32,
    /// Multiplies the usual ambient colour.
    pub ambient_tint: [f32; 3],
    /// Multiplies the sky dome's texture, or is the whole sky when overcast.
    pub sky_tint: [f32; 3],
    /// Cloud hides the blue sky texture: the dome shows only `sky_tint`.
    pub overcast: bool,
    /// Precipitation, 0 for none to 1 for a storm's downpour.
    pub rain: f32,
    /// Whether lightning flashes now and then.
    pub lightning: bool,
    /// Ambient bed levels, 0 to 1: wind, light rain and downpour.
    pub wind: f32,
    pub rain_bed: f32,
    pub downpour: f32,
}

fn rgb(hex: u32) -> [f32; 3] {
    [
        ((hex >> 16) & 0xff) as f32 / 255.,
        ((hex >> 8) & 0xff) as f32 / 255.,
        (hex & 0xff) as f32 / 255.,
    ]
}

fn mul(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}

impl Atmosphere {
    /// The map's own lighting, as the game draws it without a preset.
    pub fn of_map(map: Option<&MapEnvironment>) -> Self {
        Self {
            fog_color: rgb(map.and_then(|e| e.fog_color).unwrap_or(FOG_COLOR)),
            fog_start: map.and_then(|e| e.fog_start).unwrap_or(FOG_START),
            fog_end: map.and_then(|e| e.fog_end).unwrap_or(FOG_END),
            sun_direction: map.and_then(|e| e.sun_direction).unwrap_or(SUN_DIRECTION),
            sun_illuminance: map
                .and_then(|e| e.sun_illuminance)
                .unwrap_or(SUN_ILLUMINANCE),
            sun_color: rgb(map.and_then(|e| e.sun_color).unwrap_or(SUN_COLOR)),
            ambient_brightness: map
                .and_then(|e| e.ambient_brightness)
                .unwrap_or(AMBIENT_BRIGHTNESS),
            ambient_tint: map.and_then(|e| e.ambient_tint).map_or([1.; 3], rgb),
            sky_tint: map.and_then(|e| e.sky_tint).map_or([1.; 3], rgb),
            overcast: false,
            rain: 0.,
            lightning: false,
            wind: 0.,
            rain_bed: 0.,
            downpour: 0.,
        }
    }

    /// The map's lighting with the admin's presets applied.
    pub fn new(map: Option<&MapEnvironment>, env: Environment) -> Self {
        let mut a = Self::of_map(map);
        // Time of day sets where the light comes from and its colour.
        let light = match env.time {
            TimeOfDay::Default => None,
            TimeOfDay::Day => Some(([4., 9., 2.], 88000., 0xfff6ea, 1.05, 0xffffff, 0xffffff)),
            // A low sun in the east, warm light and a pink sky.
            TimeOfDay::Dawn => Some(([-9., 1.7, 3.], 21000., 0xffb37c, 0.5, 0xffd9c4, 0xf2b896)),
            // Western sun casts long shadows. Cool skylight keeps doorways readable.
            TimeOfDay::Sunset => {
                Some(([9., 1.45, -2.], 16500., 0xff9752, 0.44, 0xb9c9ed, 0xffac89))
            }
            // Moonlight: faint and blue. Night vision is the answer.
            TimeOfDay::Night => Some(([3., 7., -5.], 900., 0x9db4ff, 0.06, 0x8ea6ff, 0x141c33)),
        };
        if let Some((dir, lux, sun, ambient, ambient_tint, sky)) = light {
            a.sun_direction = dir;
            a.sun_illuminance = lux;
            a.sun_color = rgb(sun);
            a.ambient_brightness = AMBIENT_BRIGHTNESS * ambient;
            a.ambient_tint = rgb(ambient_tint);
            a.sky_tint = rgb(sky);
            a.fog_color = mul(rgb(FOG_COLOR), rgb(sky));
        }
        // Weather dims the sun, closes in the fog and brings rain.
        let w = match env.weather {
            Weather::Default => None,
            //            sun  amb   fog start, end, colour, sky   rain lightning wind rain downpour
            // A light aerial haze beyond close combat, about 9% at 100 m.
            Weather::Clear => Some((
                1.0, 1.0, 35., 720., FOG_COLOR, 0xffffff, 0., false, 0., 0., 0.,
            )),
            Weather::Clouded => Some((
                0.25, 0.9, 50., 320., 0xb4bbc0, 0xa9b0b6, 0., false, 0.22, 0., 0.,
            )),
            Weather::Drizzle => Some((
                0.18, 0.85, 40., 240., 0xaab1b6, 0x9aa1a7, 0.25, false, 0.12, 0.22, 0.,
            )),
            Weather::Rain => Some((
                0.1, 0.8, 25., 170., 0x99a0a5, 0x868d93, 0.65, false, 0.18, 0.12, 0.32,
            )),
            Weather::LightFog => Some((
                0.6, 0.95, 8., 130., 0xc9ced1, 0xc4c9cc, 0., false, 0., 0., 0.,
            )),
            Weather::DenseFog => Some((
                0.35, 0.9, 1., 42., 0xc2c7ca, 0xbfc4c7, 0., false, 0., 0., 0.,
            )),
            Weather::Snow => Some((
                0.16, 1.05, 8., 105., 0xd4dce4, 0xbfc9d0, 0., false, 0.16, 0., 0.,
            )),
            Weather::Storm => Some((
                0.05, 0.6, 20., 140., 0x6d747a, 0x50565c, 1.0, true, 0.38, 0., 0.45,
            )),
        };
        if let Some((sun, ambient, start, end, fog, sky, rain, lightning, wind, bed, downpour)) = w
        {
            a.sun_illuminance *= sun;
            a.ambient_brightness *= ambient;
            a.fog_start = start;
            a.fog_end = end;
            // Overcast colours darken with the time of day's sky.
            let time_tint = if env.time == TimeOfDay::Default {
                [1.; 3]
            } else {
                a.sky_tint
            };
            a.fog_color = mul(rgb(fog), time_tint);
            a.sky_tint = mul(rgb(sky), time_tint);
            a.overcast = !matches!(env.weather, Weather::Clear);
            a.rain = rain;
            a.lightning = lightning;
            a.wind = wind;
            a.rain_bed = bed;
            a.downpour = downpour;
        }
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_keeps_the_maps_own_lighting() {
        let map = MapEnvironment {
            fog_color: Some(0x102030),
            fog_start: Some(12.),
            fog_end: Some(99.),
            sun_direction: Some([1., 2., 3.]),
            sun_illuminance: Some(1234.),
            ambient_brightness: Some(77.),
            ..Default::default()
        };
        let a = Atmosphere::new(Some(&map), Environment::default());
        assert_eq!(a, Atmosphere::of_map(Some(&map)));
        assert_eq!(
            (a.fog_start, a.fog_end, a.sun_illuminance),
            (12., 99., 1234.)
        );
        assert_eq!(a.sun_direction, [1., 2., 3.]);
        assert_eq!(a.ambient_brightness, 77.);
        // Without a map setting, the game's usual light.
        let plain = Atmosphere::new(None, Environment::default());
        assert_eq!((plain.fog_start, plain.fog_end), (FOG_START, FOG_END));
        assert_eq!(plain.sun_illuminance, SUN_ILLUMINANCE);
        assert_eq!((plain.rain, plain.lightning), (0., false));
    }

    #[test]
    fn a_night_map_brings_its_own_moonlight_until_an_admin_sets_the_time() {
        let night = MapEnvironment {
            sun_illuminance: Some(2400.),
            sun_color: Some(0xb4c8ff),
            ambient_tint: Some(0x8ea6ff),
            sky_tint: Some(0x0c1428),
            ..Default::default()
        };
        let a = Atmosphere::new(Some(&night), Environment::default());
        assert_eq!(a.sun_color, rgb(0xb4c8ff));
        assert_eq!(a.ambient_tint, rgb(0x8ea6ff));
        assert_eq!(a.sky_tint, rgb(0x0c1428));
        assert!(a.sun_color[2] > a.sun_color[0], "moonlight is blue");
        // An admin's time of day still wins.
        let day = Atmosphere::new(
            Some(&night),
            Environment {
                time: TimeOfDay::Day,
                ..Default::default()
            },
        );
        assert_eq!(day.sky_tint, [1.; 3]);
        assert!(day.sun_illuminance > 10. * a.sun_illuminance);
        // Maps without the fields keep the usual daylight colours.
        let plain = Atmosphere::of_map(None);
        assert_eq!((plain.ambient_tint, plain.sky_tint), ([1.; 3], [1.; 3]));
        assert_eq!(plain.sun_color, rgb(SUN_COLOR));
    }

    #[test]
    fn clear_keeps_nearby_targets_sharp_and_softens_the_distance() {
        let clear = Atmosphere::new(
            None,
            Environment {
                weather: Weather::Clear,
                ..Default::default()
            },
        );
        // The camera uses linear fog between the two distances.
        let haze = |distance: f32| {
            ((distance - clear.fog_start) / (clear.fog_end - clear.fog_start)).clamp(0., 1.)
        };
        assert_eq!(haze(30.), 0.);
        assert!((0.01..0.05).contains(&haze(50.)));
        assert!((0.07..0.12).contains(&haze(100.)));
    }

    #[test]
    fn presets_order_light_visibility_and_rain_as_named() {
        let at = |time, weather| Atmosphere::new(None, Environment { time, weather });
        let (day, dawn, night) = (
            at(TimeOfDay::Day, Weather::Default),
            at(TimeOfDay::Dawn, Weather::Default),
            at(TimeOfDay::Night, Weather::Default),
        );
        assert!(day.sun_illuminance > dawn.sun_illuminance);
        assert!(dawn.sun_illuminance > 10. * night.sun_illuminance);
        assert!(night.ambient_brightness < 0.1 * day.ambient_brightness);
        // Dawn's sun is low and night's light is blue.
        let elevation = |d: [f32; 3]| d[1] / (d[0] * d[0] + d[2] * d[2]).sqrt();
        assert!(elevation(dawn.sun_direction) < 0.25 && elevation(day.sun_direction) > 1.);
        let sunset = at(TimeOfDay::Sunset, Weather::Default);
        assert!(sunset.sun_direction[0] * dawn.sun_direction[0] < 0.);
        assert!((0.0..0.25).contains(&elevation(sunset.sun_direction)));
        assert!(sunset.sun_color[0] > sunset.sun_color[2]);
        assert!(sunset.ambient_tint[0] < sunset.ambient_tint[2]);
        assert!(night.sun_color[2] > night.sun_color[0]);

        let w = |weather| at(TimeOfDay::Default, weather);
        let ends: Vec<f32> = [
            Weather::Clear,
            Weather::Clouded,
            Weather::Drizzle,
            Weather::Rain,
            Weather::LightFog,
            Weather::DenseFog,
        ]
        .map(|weather| w(weather).fog_end)
        .into();
        assert!(ends.windows(2).all(|p| p[0] > p[1]), "{ends:?}");
        assert!(w(Weather::Clear).fog_end > FOG_END && w(Weather::DenseFog).fog_end < 50.);
        // Clouds, rain and storm dim the sun, the storm most.
        let suns = [
            Weather::Clear,
            Weather::Clouded,
            Weather::Rain,
            Weather::Storm,
        ]
        .map(|weather| w(weather).sun_illuminance);
        assert!(suns.windows(2).all(|p| p[0] > p[1]), "{suns:?}");
        // Precipitation grows from drizzle to storm, and only a storm flashes.
        let rains = [
            Weather::Clouded,
            Weather::Drizzle,
            Weather::Rain,
            Weather::Storm,
        ]
        .map(|weather| w(weather).rain);
        assert!(rains.windows(2).all(|p| p[0] < p[1]), "{rains:?}");
        for weather in Weather::ALL {
            assert_eq!(
                w(weather).lightning,
                weather == Weather::Storm,
                "{weather:?}"
            );
        }
        // Any cloud hides the blue sky for a grey one; a clear sky keeps it.
        for weather in Weather::ALL {
            let blue = matches!(weather, Weather::Default | Weather::Clear);
            assert_eq!(w(weather).overcast, !blue, "{weather:?}");
            if !blue {
                let [r, g, b] = w(weather).sky_tint;
                assert!(b - r < 0.08 && (g - r).abs() < 0.08, "{weather:?} is grey");
            }
        }
        let snow = w(Weather::Snow);
        assert!(snow.fog_end < w(Weather::Rain).fog_end);
        assert!(snow.wind > 0. && !snow.lightning);
        assert_eq!((snow.rain, snow.rain_bed, snow.downpour), (0., 0., 0.));
        // Weather at night stays dark.
        let storm_night = at(TimeOfDay::Night, Weather::Storm);
        assert!(storm_night.sun_illuminance < night.sun_illuminance);
        assert!(storm_night.sky_tint.iter().all(|&c| c < 0.1));
    }

    #[test]
    fn preset_words_parse_in_any_case_and_spacing() {
        assert_eq!(TimeOfDay::parse("night"), Some(TimeOfDay::Night));
        assert_eq!(TimeOfDay::parse("DAWN"), Some(TimeOfDay::Dawn));
        assert_eq!(TimeOfDay::parse("noon"), None);
        for weather in Weather::ALL {
            assert_eq!(Weather::parse(&weather.slug()), Some(weather));
            assert_eq!(Weather::parse(weather.label()), Some(weather));
        }
        assert_eq!(Weather::parse("dense-fog"), Some(Weather::DenseFog));
        assert_eq!(Weather::parse("hail"), None);
    }
}
