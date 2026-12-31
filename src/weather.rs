//! Time of day and weather presets an admin sets on a live server (#491).
//!
//! The server keeps one [`Environment`] and sends it to every client,
//! late joiners included. A client turns it into an [`Atmosphere`] with the
//! map's own lighting as the base: `Default` keeps the map's value, and any
//! other preset replaces or scales it. The admin can also turn the sun to any
//! side; the time of day still sets its height. A change applies at once, with no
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
    /// A clock time, in minutes after midnight, that an admin stepped or typed.
    At(u16),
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

/// What the server sends: the admin's time of day, weather and sun direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Environment {
    pub time: TimeOfDay,
    pub weather: Weather,
    /// The bearing the sun or moon shines from, 1 to 360, or `None` for where
    /// the time of day puts it. Skipped here so replays saved before it still
    /// load: [`crate::net::replay`] and the transport carry it on its own.
    #[serde(skip)]
    pub sun: Option<u16>,
}

/// How far one press of the sun's `<<` or `>>` turns it, in degrees.
const SUN_STEP: u16 = 10;

/// The side `direction` lies on, in degrees clockwise on the minimap: 90 is
/// its right edge, 180 the bottom and 360 the top.
pub fn bearing(direction: [f32; 3]) -> u16 {
    let degrees = direction[0].atan2(-direction[2]).to_degrees();
    match degrees.rem_euclid(360.).round() as u16 {
        0 => 360,
        degrees => degrees,
    }
}

/// The next round bearing after `from`, or the one before it, running on
/// past 360.
pub fn turned(from: u16, on: bool) -> u16 {
    let tens = if on {
        from / SUN_STEP + 1
    } else {
        from.div_ceil(SUN_STEP) + 360 / SUN_STEP - 1
    };
    match tens * SUN_STEP % 360 {
        0 => 360,
        degrees => degrees,
    }
}

/// `auto`, or a whole number of degrees from 1 to 360.
pub fn parse_sun(word: &str) -> Option<Option<u16>> {
    if word.eq_ignore_ascii_case("auto") {
        return Some(None);
    }
    let digits = !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit());
    let degrees = word.parse().ok().filter(|d| (1..=360).contains(d))?;
    digits.then_some(Some(degrees))
}

/// What `/sun` takes for this direction.
pub fn sun_name(sun: Option<u16>) -> String {
    sun.map_or("auto".into(), |degrees| degrees.to_string())
}

/// Minutes in a day.
const DAY: u16 = 24 * 60;
/// How far one press of the F5 clock's `<<` or `>>` moves the time, in minutes.
pub const TIME_STEP: i16 = 30;
/// Where stepping starts on a map's own light, which names no clock time.
const NOON: u16 = 12 * 60;
/// The sun is up between these minutes and the moon for the rest of the day.
const SUNRISE: u16 = 6 * 60;
const SUNSET: u16 = 18 * 60;

impl TimeOfDay {
    /// The presets, one button each in F5. Clock times are not among them.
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
            Self::At(_) => "Clock",
        }
    }

    /// What `/time` takes for this: a preset's label or a time as `14:30`.
    pub fn name(self) -> String {
        match self {
            Self::At(minutes) => format!("{:02}:{:02}", minutes / 60, minutes % 60),
            preset => preset.label().into(),
        }
    }

    /// Minutes after midnight whose light is closest to this. `None` for the
    /// map's own light.
    pub fn minutes(self) -> Option<u16> {
        match self {
            Self::Default => None,
            Self::Dawn => Some(6 * 60 + 30),
            Self::Day => Some(13 * 60 + 30),
            Self::Sunset => Some(17 * 60 + 30),
            Self::Night => Some(0),
            Self::At(minutes) => Some(minutes % DAY),
        }
    }

    /// The clock time `change` minutes later, or earlier when negative,
    /// running on past midnight.
    pub fn stepped(self, change: i16) -> Self {
        let from = i32::from(self.minutes().unwrap_or(NOON));
        Self::At((from + i32::from(change)).rem_euclid(i32::from(DAY)) as u16)
    }

    /// A preset's label in any case, or a 24-hour time as `14:30` or `7:05`.
    pub fn parse(word: &str) -> Option<Self> {
        if let Some((hours, minutes)) = word.split_once(':') {
            let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
            if !(1..=2).contains(&hours.len()) || minutes.len() != 2 {
                return None;
            }
            if !digits(hours) || !digits(minutes) {
                return None;
            }
            let (hours, minutes): (u16, u16) = (hours.parse().ok()?, minutes.parse().ok()?);
            return (hours < 24 && minutes < 60).then_some(Self::At(hours * 60 + minutes));
        }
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

    /// The wind, in metres per second. It blows across the maps toward +X,
    /// the way rain and snow slant, and carries rockets with it.
    pub fn wind(self) -> bevy::math::Vec3 {
        let speed = match self {
            Self::LightFog | Self::DenseFog => 1.,
            Self::Default | Self::Clear => 2.,
            Self::Drizzle => 3.,
            Self::Clouded | Self::Snow => 4.,
            Self::Rain => 6.,
            Self::Storm => 12.,
        };
        bevy::math::Vec3::X * speed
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

/// How fast each colour channel fades into the fog, against green. Blue
/// light scatters most, so distant scenery takes on the air's colour blue
/// first and red last: aerial perspective.
pub const FOG_CHANNELS: [f32; 3] = [0.85, 1., 1.2];
/// The fog's optical depth at `fog_end` in green: 3% of a far object's
/// colour still shows there, and almost none a little beyond.
const FOG_DEPTH_AT_END: f32 = 3.5;
/// How much faster the fog thickens than plain exponential fog. The fog's
/// density doubles every `(fog_end - fog_start) / FOG_THICKENING` metres.
const FOG_THICKENING: f32 = 3.4;

/// The fog beyond its clear zone: nothing within `start`, then per-channel
/// optical depth `density * u * (1 + u / growth)` at `u` metres beyond it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogCurve {
    pub start: f32,
    pub growth: f32,
    pub density: [f32; 3],
}

impl FogCurve {
    /// How much of the fog covers an object `distance` metres away, per
    /// channel: 0 shows it as it is and 1 hides it in the fog colour.
    pub fn haze(&self, distance: f32) -> [f32; 3] {
        let beyond = (distance - self.start).max(0.);
        let depth = beyond * (1. + beyond / self.growth);
        self.density.map(|d| 1. - (-d * depth).exp())
    }
}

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
    /// Where the sky texture shows its sun: where the light is. `None` keeps
    /// the usual painted sky, whose sun is at [`SUN_DIRECTION`].
    pub sky_sun: Option<[f32; 3]>,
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

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// The light a time of day sets.
struct Light {
    direction: [f32; 3],
    illuminance: f32,
    color: [f32; 3],
    /// A share of [`AMBIENT_BRIGHTNESS`].
    ambient: f32,
    ambient_tint: [f32; 3],
    sky_tint: [f32; 3],
}

impl Light {
    fn new(
        direction: [f32; 3],
        illuminance: f32,
        color: u32,
        ambient: f32,
        ambient_tint: u32,
        sky_tint: u32,
    ) -> Self {
        Self {
            direction,
            illuminance,
            color: rgb(color),
            ambient,
            ambient_tint: rgb(ambient_tint),
            sky_tint: rgb(sky_tint),
        }
    }

    /// The light at `minutes` after midnight. The sun crosses the sky from
    /// east (-X) to west (+X) by day and the moon follows by night. Each
    /// fades out at the horizon, so the change from one to the other does
    /// not show. Between the hours below the light blends evenly.
    fn at(minutes: u16) -> Self {
        // Hour, lux, light colour, ambient share, ambient tint and sky tint.
        // 0:00, 6:30, 13:30 and 17:30 match Night, Dawn, Day and Sunset.
        const HOURS: [(f32, f32, u32, f32, u32, u32); 14] = [
            (0., 900., 0x9db4ff, 0.06, 0x8ea6ff, 0x141c33),
            (4.5, 900., 0x9db4ff, 0.06, 0x8ea6ff, 0x141c33),
            (5.5, 300., 0x9db4ff, 0.14, 0x9fb0f0, 0x434664),
            (6., 0., 0xff9a62, 0.28, 0xc8bfe0, 0xa5828c),
            (6.5, 21000., 0xffb37c, 0.5, 0xffd9c4, 0xf2b896),
            (8., 55000., 0xffe0b8, 0.85, 0xfff0e6, 0xfcebe0),
            (10., 80000., 0xfff2de, 1., 0xffffff, 0xffffff),
            (13.5, 88000., 0xfff6ea, 1.05, 0xffffff, 0xffffff),
            (16., 60000., 0xffe4be, 0.85, 0xf2f4fc, 0xfceee4),
            (17.5, 16500., 0xff9752, 0.44, 0xb9c9ed, 0xffac89),
            (18., 0., 0xff8448, 0.28, 0xa8b8ee, 0xa5788a),
            (18.5, 300., 0x9db4ff, 0.14, 0x9aaef4, 0x434664),
            (19.5, 900., 0x9db4ff, 0.06, 0x8ea6ff, 0x141c33),
            (24., 900., 0x9db4ff, 0.06, 0x8ea6ff, 0x141c33),
        ];
        let minutes = minutes % DAY;
        let hour = f32::from(minutes) / 60.;
        let next = HOURS.iter().position(|h| h.0 > hour).unwrap_or(1);
        let (a, b) = (HOURS[next - 1], HOURS[next]);
        let t = (hour - a.0) / (b.0 - a.0);
        let blend = |a: f32, b: f32| a + (b - a) * t;
        let tint = |a: u32, b: u32| mix(rgb(a), rgb(b), t);

        let sun = (SUNRISE..SUNSET).contains(&minutes);
        // The sun leans the way Dawn and Sunset do at either end of its path.
        let (rises, height, side, lean) = if sun {
            (SUNRISE, 0.96, 0.28, 0.3)
        } else {
            (SUNSET, 0.81, -0.58, 0.)
        };
        let up = f32::from((minutes + DAY - rises) % DAY) / f32::from(DAY / 2);
        let (sin, cos) = (up * std::f32::consts::PI).sin_cos();
        Self {
            // Shadows need a light at least a little above the ground.
            direction: [-cos, (height * sin).max(0.05), side * sin + lean * cos],
            illuminance: blend(a.1, b.1),
            color: tint(a.2, b.2),
            ambient: blend(a.3, b.3),
            ambient_tint: tint(a.4, b.4),
            sky_tint: tint(a.5, b.5),
        }
    }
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
            sky_sun: None,
            rain: 0.,
            lightning: false,
            wind: 0.,
            rain_bed: 0.,
            downpour: 0.,
        }
        .painted_at_the_light()
    }

    /// The sky's halo, the fog's sun glow and the sky light all follow the
    /// light, so the dome is painted with its sun wherever the light is.
    fn painted_at_the_light(mut self) -> Self {
        self.sky_sun = (self.sun_direction != SUN_DIRECTION).then_some(self.sun_direction);
        self
    }

    /// The clear air's curve: clear to `fog_start`, thickening to all but
    /// hide what stands at `fog_end`. Under cloud the fog is water droplets,
    /// which grey every colour alike: those weathers keep their linear fog
    /// between the two distances, and this is `None`.
    pub fn fog_curve(&self) -> Option<FogCurve> {
        if self.overcast {
            return None;
        }
        let range = (self.fog_end - self.fog_start).max(1.);
        let density = FOG_DEPTH_AT_END / (range * (1. + FOG_THICKENING));
        Some(FogCurve {
            start: self.fog_start,
            growth: range / FOG_THICKENING,
            density: FOG_CHANNELS.map(|c| c * density),
        })
    }

    /// The map's lighting with the admin's presets applied.
    pub fn new(map: Option<&MapEnvironment>, env: Environment) -> Self {
        let mut a = Self::of_map(map);
        // Time of day sets where the light comes from and its colour.
        let light = match env.time {
            TimeOfDay::Default => None,
            TimeOfDay::Day => Some(Light::new(
                [4., 9., 2.],
                88000.,
                0xfff6ea,
                1.05,
                0xffffff,
                0xffffff,
            )),
            // A low sun in the east, warm light and a pink sky.
            TimeOfDay::Dawn => Some(Light::new(
                [-9., 1.7, 3.],
                21000.,
                0xffb37c,
                0.5,
                0xffd9c4,
                0xf2b896,
            )),
            // Western sun casts long shadows. Cool skylight keeps doorways readable.
            TimeOfDay::Sunset => Some(Light::new(
                [9., 1.45, -2.],
                16500.,
                0xff9752,
                0.44,
                0xb9c9ed,
                0xffac89,
            )),
            // Moonlight: faint and blue. Night vision is the answer.
            TimeOfDay::Night => Some(Light::new(
                [3., 7., -5.],
                900.,
                0x9db4ff,
                0.06,
                0x8ea6ff,
                0x141c33,
            )),
            TimeOfDay::At(minutes) => Some(Light::at(minutes)),
        };
        if let Some(light) = light {
            a.sun_direction = light.direction;
            a.sun_illuminance = light.illuminance;
            a.sun_color = light.color;
            a.ambient_brightness = AMBIENT_BRIGHTNESS * light.ambient;
            a.ambient_tint = light.ambient_tint;
            a.sky_tint = light.sky_tint;
            a.fog_color = mul(rgb(FOG_COLOR), light.sky_tint);
        }
        // The admin's side of the sky, at the height the time of day gives.
        if let Some(degrees) = env.sun {
            let [x, y, z] = a.sun_direction;
            let (sin, cos) = f32::from(degrees).to_radians().sin_cos();
            let out = x.hypot(z);
            a.sun_direction = [sin * out, y, -cos * out];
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
        a.painted_at_the_light()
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
        // Every colour channel: blue fades first, red last.
        let curve = clear.fog_curve().expect("clear air");
        let haze = |distance: f32| curve.haze(distance);
        assert_eq!(haze(30.), [0.; 3]);
        for h in haze(50.) {
            assert!((0.01..0.05).contains(&h), "{h} at 50 m");
        }
        for h in haze(100.) {
            assert!((0.07..0.12).contains(&h), "{h} at 100 m");
        }
        let [r, g, b] = haze(250.);
        assert!(r < g && g < b, "distant scenery turns blue");
        // Further out the air thickens faster than the old linear fog, and
        // scenery at the fog's end is all but hidden.
        assert!(g > 0.36, "{g} at 250 m");
        for h in haze(clear.fog_end) {
            assert!(h > 0.94, "{h} at the fog's end");
        }
    }

    #[test]
    fn clear_air_keeps_its_clear_zone_and_hides_its_far_end() {
        let weather = |weather| {
            Atmosphere::new(
                None,
                Environment {
                    weather,
                    ..Default::default()
                },
            )
        };
        // Cloud, rain, snow and fog keep the linear fog their visibility is
        // tuned for.
        for w in Weather::ALL {
            let clear_air = matches!(w, Weather::Default | Weather::Clear);
            assert_eq!(weather(w).fog_curve().is_some(), clear_air, "{w:?}");
        }
        let mut fogs = vec![weather(Weather::Default), weather(Weather::Clear)];
        // A map's own fog distances keep their meaning.
        let map = MapEnvironment {
            fog_start: Some(110.),
            fog_end: Some(540.),
            ..Default::default()
        };
        fogs.push(Atmosphere::of_map(Some(&map)));
        for a in fogs {
            let curve = a.fog_curve().expect("clear air");
            assert_eq!(curve.haze(a.fog_start), [0.; 3]);
            let middle = curve.haze((a.fog_start + a.fog_end) / 2.);
            let end = curve.haze(a.fog_end);
            let beyond = curve.haze(a.fog_end * 1.5);
            for i in 0..3 {
                assert!((0.35..0.9).contains(&middle[i]), "{a:?}: {middle:?}");
                assert!(end[i] > 0.94 && beyond[i] > 0.99, "{a:?}: {end:?}");
            }
        }
    }

    #[test]
    fn presets_order_light_visibility_and_rain_as_named() {
        let at = |time, weather| {
            Atmosphere::new(
                None,
                Environment {
                    time,
                    weather,
                    sun: None,
                },
            )
        };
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
    fn the_sun_turns_to_any_side_and_keeps_its_height_and_light() {
        let mut times = TimeOfDay::ALL.to_vec();
        times.extend((0..24).map(|hour| TimeOfDay::At(hour * 60)));
        for time in times {
            let env = Environment {
                time,
                ..Default::default()
            };
            let auto = Atmosphere::new(None, env);
            for degrees in [1, 45, 90, 180, 233, 270, 360] {
                let sun = Some(degrees);
                let a = Atmosphere::new(None, Environment { sun, ..env });
                assert_eq!(bearing(a.sun_direction), degrees, "{time:?}");
                assert_eq!(a.sun_direction[1], auto.sun_direction[1]);
                let length = |d: [f32; 3]| d.iter().map(|v| v * v).sum::<f32>().sqrt();
                let (now, before) = (length(a.sun_direction), length(auto.sun_direction));
                assert!((now - before).abs() < 1e-4);
                assert_eq!(a.sky_sun, Some(a.sun_direction), "the painted sun follows");
                let same_place = Atmosphere {
                    sun_direction: auto.sun_direction,
                    sky_sun: auto.sky_sun,
                    ..a
                };
                assert_eq!(same_place, auto, "nothing else changes");
            }
        }
        // The top of the minimap is -Z and its right edge is +X.
        assert_eq!(bearing([0., 1., -1.]), 360);
        assert_eq!(bearing([1., 1., 0.]), 90);
    }

    #[test]
    fn sun_steps_land_on_tens_and_run_on_past_360() {
        for (from, less, more) in [(1, 360, 10), (10, 360, 20), (73, 70, 80), (180, 170, 190)] {
            assert_eq!((turned(from, false), turned(from, true)), (less, more));
        }
        assert_eq!((turned(355, true), turned(360, true)), (360, 10));
        assert_eq!((turned(355, false), turned(360, false)), (350, 350));
    }

    #[test]
    fn sun_directions_parse_from_1_to_360_or_auto() {
        assert_eq!(parse_sun("AUTO"), Some(None));
        assert_eq!(parse_sun("1"), Some(Some(1)));
        assert_eq!(parse_sun("360"), Some(Some(360)));
        for word in ["", "0", "361", "-5", "+5", "90.5", "east", "99999"] {
            assert_eq!(parse_sun(word), None, "{word:?}");
        }
        for sun in [None, Some(1), Some(360)] {
            assert_eq!(parse_sun(&sun_name(sun)), Some(sun));
        }
    }

    #[test]
    fn clock_steps_run_through_the_day_and_past_midnight() {
        let at = |h: u16, m: u16| TimeOfDay::At(h * 60 + m);
        assert_eq!(TimeOfDay::Default.stepped(TIME_STEP), at(12, 30));
        assert_eq!(TimeOfDay::Dawn.stepped(TIME_STEP), at(7, 0));
        assert_eq!(TimeOfDay::Sunset.stepped(-TIME_STEP), at(17, 0));
        assert_eq!(TimeOfDay::Night.stepped(-TIME_STEP), at(23, 30));
        assert_eq!(at(23, 30).stepped(TIME_STEP), at(0, 0));
        assert_eq!(at(14, 37).stepped(-TIME_STEP), at(14, 7));
    }

    #[test]
    fn the_sun_crosses_the_sky_with_the_clock_and_the_light_never_jumps() {
        let at = |minutes| {
            Atmosphere::new(
                None,
                Environment {
                    time: TimeOfDay::At(minutes),
                    ..Default::default()
                },
            )
        };
        let hour = |h: u16| at(h * 60);
        // East in the morning, high at noon and west in the evening.
        for h in 7..17 {
            assert!(hour(h).sun_direction[0] < hour(h + 1).sun_direction[0]);
        }
        assert!(hour(8).sun_direction[0] < -0.5 && hour(16).sun_direction[0] > 0.5);
        for h in 6..12 {
            assert!(hour(h).sun_direction[1] < hour(h + 1).sun_direction[1]);
            assert!(hour(h).sun_illuminance < hour(h + 1).sun_illuminance);
        }
        assert!(hour(2).sun_color[2] > hour(2).sun_color[0], "moonlight");
        for minutes in 0..DAY {
            let (a, b) = (at(minutes), at((minutes + 1) % DAY));
            assert!(a.sun_direction[1] > 0.);
            assert_eq!(a.sky_sun, Some(a.sun_direction));
            assert!((a.sun_illuminance - b.sun_illuminance).abs() < 1000.);
            assert!((a.ambient_brightness - b.ambient_brightness).abs() < 60.);
            for i in 0..3 {
                assert!((a.sky_tint[i] - b.sky_tint[i]).abs() < 0.02, "{minutes}");
            }
            // The light only changes sides while it is almost out.
            if (a.sun_direction[0] - b.sun_direction[0]).abs() > 0.1 {
                assert!(
                    a.sun_illuminance.max(b.sun_illuminance) < 1000.,
                    "{minutes}"
                );
            }
        }
        // A preset and its clock time give the same brightness and colours.
        for time in [
            TimeOfDay::Dawn,
            TimeOfDay::Day,
            TimeOfDay::Sunset,
            TimeOfDay::Night,
        ] {
            let preset = Atmosphere::new(
                None,
                Environment {
                    time,
                    ..Default::default()
                },
            );
            let clock = at(time.minutes().unwrap());
            assert_eq!(preset.sky_sun, Some(preset.sun_direction));
            assert_eq!(clock.sun_illuminance, preset.sun_illuminance, "{time:?}");
            assert_eq!(clock.sun_color, preset.sun_color, "{time:?}");
            assert_eq!(clock.sky_tint, preset.sky_tint, "{time:?}");
            assert_eq!(clock.ambient_brightness, preset.ambient_brightness);
            // The sun also stands within ten degrees of where the preset has it.
            let [a, b] = [clock, preset].map(|a| bevy::math::Vec3::from(a.sun_direction));
            assert!(
                time == TimeOfDay::Night || a.angle_between(b) < 0.17,
                "{time:?}"
            );
        }
    }

    #[test]
    fn preset_words_parse_in_any_case_and_spacing() {
        assert_eq!(TimeOfDay::parse("night"), Some(TimeOfDay::Night));
        assert_eq!(TimeOfDay::parse("DAWN"), Some(TimeOfDay::Dawn));
        assert_eq!(TimeOfDay::parse("noon"), None);
        assert_eq!(TimeOfDay::parse("14:30"), Some(TimeOfDay::At(870)));
        assert_eq!(TimeOfDay::parse("7:05"), Some(TimeOfDay::At(425)));
        for bad in [
            "24:00", "12:60", "12:5", ":30", "12:", "+1:30", "1:+3", "1:2:3", "é:30",
        ] {
            assert_eq!(TimeOfDay::parse(bad), None, "{bad}");
        }
        for time in TimeOfDay::ALL.into_iter().chain([TimeOfDay::At(5)]) {
            assert_eq!(TimeOfDay::parse(&time.name()), Some(time));
        }
        for weather in Weather::ALL {
            assert_eq!(Weather::parse(&weather.slug()), Some(weather));
            assert_eq!(Weather::parse(weather.label()), Some(weather));
        }
        assert_eq!(Weather::parse("dense-fog"), Some(Weather::DenseFog));
        assert_eq!(Weather::parse("hail"), None);
    }
}
