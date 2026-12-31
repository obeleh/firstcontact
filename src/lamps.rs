//! The map's lamps reach less far by day. Every pixel in a lamp's range
//! adds up its light, so the 42 lamps of Embassy cost about as much as the
//! whole far shadow cascade. In daylight the outer part of each pool is
//! only a small fraction of the light already there, so each lamp ends
//! where it adds less than [`DAY_SHARE`] of the sun's illuminance. At dusk
//! and at night the sun is dim and every lamp keeps its full range.
use super::atmosphere::Sky;
use bevy::prelude::*;

/// The share of the sun's illuminance below which a lamp's light ends.
const DAY_SHARE: f32 = 0.02;

/// A lamp placed by the map, with the range the map gives it.
#[derive(Component)]
pub(super) struct MapLamp {
    pub range: f32,
}

/// How far a lamp of `intensity` lumens reaches while the sun gives
/// `sun_illuminance` lux.
fn range(intensity: f32, map_range: f32, sun_illuminance: f32) -> f32 {
    let cutoff = DAY_SHARE * sun_illuminance;
    if cutoff <= 0. {
        return map_range;
    }
    // Candela from lumens; illuminance falls with the square of distance.
    let candela = intensity / (4. * std::f32::consts::PI);
    (candela / cutoff).sqrt().clamp(0.5, map_range)
}

pub(super) fn daylight(sky: Option<Res<Sky>>, mut lamps: Query<(&MapLamp, &mut PointLight)>) {
    let Some(sky) = sky else { return };
    for (lamp, mut light) in &mut lamps {
        let wanted = range(light.intensity, lamp.range, sky.now.sun_illuminance);
        if (light.range - wanted).abs() > 0.01 {
            light.range = wanted;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lamps_reach_their_map_range_at_night_and_less_in_full_sun() {
        // A street lamp of 650 000 lm with an 8 m range.
        assert_eq!(range(650_000., 8., 0.), 8.);
        assert_eq!(range(650_000., 8., 0.3), 8.);
        let noon = range(650_000., 8., 76_500.);
        assert!((5. ..6.).contains(&noon), "{noon}");
        // Where it now ends, the lamp adds 2% of the sun.
        let lux = 650_000. / (4. * std::f32::consts::PI) / (noon * noon);
        assert!((lux / 76_500. - DAY_SHARE).abs() < 1e-3);
        // A dim lamp never shrinks to nothing.
        assert_eq!(range(1., 6., 76_500.), 0.5);
    }
}
