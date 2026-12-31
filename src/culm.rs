//! Rest shape shared by Temple rendering and the designer's collision-free pin.
use bevy::math::Vec3;

pub const BOWS: [f32; 6] = [0.05, 0.085, 0.11, 0.065, 0.13, 0.095];

pub fn variant([x, _, z]: [f32; 3]) -> u32 {
    let hash = (x.to_bits() ^ z.to_bits().rotate_left(13)).wrapping_mul(0x9E37_79B1);
    (hash >> 16) % BOWS.len() as u32
}

/// Fraction t rises from the foot to the tip, curving towards local +X.
pub fn spine(variant: u32, height: f32, t: f32) -> Vec3 {
    Vec3::new(
        BOWS[variant as usize] * height * t.powf(2.2),
        height * (t - 0.5),
        0.,
    )
}

pub fn radius(diameter: f32, t: f32) -> f32 {
    let crown = ((t - 0.55) / 0.45).clamp(0., 1.);
    let taper = crown * crown * (3. - 2. * crown);
    0.5 * diameter * (1. - 0.78 * t.powf(1.7)) * (1. - 0.82 * taper)
}
