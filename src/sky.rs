//! Procedural high-detail seamless sky dome with multi-layer clouds and
//! sun-consistent lighting (Issue #62).
//!
//! Evaluated directly on 3D unit-sphere directions so longitude seams, polar
//! pinching, and obvious tiling repetition are mathematically eliminated.
//! Generated once at startup onto a single `1024 × 512` RGBA8 texture (same
//! single draw call as the legacy `sky.jpg`, zero per-frame GPU overhead).

use super::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

pub const SKY_WIDTH: u32 = 1024;
pub const SKY_HEIGHT: u32 = 512;

/// Matches the default `DirectionalLight` direction in `scene::setup`.
pub fn default_sun_dir() -> Vec3 {
    vec3(8., 6., 3.).normalize()
}

#[inline]
fn hash3(ix: i32, iy: i32, iz: i32) -> f32 {
    let mut n = ix
        .wrapping_mul(374_761_393)
        .wrapping_add(iy.wrapping_mul(668_265_263))
        .wrapping_add(iz.wrapping_mul(2_147_483_647));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) as u32 & 0x00ff_ffff) as f32 * (1.0 / 16_777_215.0)
}

#[inline]
fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn value_noise_3d(p: Vec3) -> f32 {
    let f = p.floor();
    let ix = f.x as i32;
    let iy = f.y as i32;
    let iz = f.z as i32;
    let u = smooth(p.x - f.x);
    let v = smooth(p.y - f.y);
    let w = smooth(p.z - f.z);

    let c000 = hash3(ix, iy, iz);
    let c100 = hash3(ix + 1, iy, iz);
    let c010 = hash3(ix, iy + 1, iz);
    let c110 = hash3(ix + 1, iy + 1, iz);
    let c001 = hash3(ix, iy, iz + 1);
    let c101 = hash3(ix + 1, iy, iz + 1);
    let c011 = hash3(ix, iy + 1, iz + 1);
    let c111 = hash3(ix + 1, iy + 1, iz + 1);

    let x00 = c000 + (c100 - c000) * u;
    let x10 = c010 + (c110 - c010) * u;
    let x01 = c001 + (c101 - c001) * u;
    let x11 = c011 + (c111 - c011) * u;
    let y0 = x00 + (x10 - x00) * v;
    let y1 = x01 + (x11 - x01) * v;
    y0 + (y1 - y0) * w
}

pub(super) fn fbm_3d(mut p: Vec3, octaves: usize) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    for _ in 0..octaves {
        sum += amp * value_noise_3d(p);
        norm += amp;
        // Irrational-ratio rotation/scale between octaves prevents grid alignment.
        p = vec3(
            p.x * 1.98 + p.z * 0.42 + 13.7,
            p.y * 2.04 - p.x * 0.31 + 7.3,
            p.z * 1.96 - p.y * 0.37 + 19.1,
        );
        amp *= 0.5;
    }
    sum / norm
}

fn cumulus_density(p: Vec3) -> f32 {
    // Domain warp for organic billowy cloud silhouettes and finer torn edges.
    let warp = vec3(
        fbm_3d(p * 0.65 + vec3(4.2, 1.3, -2.1), 3) - 0.5,
        0.0,
        fbm_3d(p * 0.65 + vec3(-3.7, 2.8, 5.4), 3) - 0.5,
    );
    let base = fbm_3d(p + warp * 0.85, 6);
    let detail = fbm_3d(p * 3.8 + vec3(11.0, 0.0, -6.5), 4);
    let eroded = base - 0.22 * (1.0 - detail);
    smooth(((eroded - 0.43) / 0.34).clamp(0.0, 1.0))
}

fn cirrus_density(p: Vec3) -> f32 {
    // Wind-sheared high-altitude wisps.
    let sheared = vec3(p.x * 1.85 + p.z * 0.45, 0.4, p.z * 0.62 - p.x * 0.22);
    let n = fbm_3d(sheared + vec3(23.1, 0.0, -14.8), 5);
    smooth(((n - 0.52) / 0.28).clamp(0.0, 1.0)) * 0.45
}

/// Evaluate sky RGB in sRGB `[0..1]` for unit direction `dir` (Y-up).
pub fn sample_sky_rgb(dir: Vec3, sun_dir: Vec3) -> Vec3 {
    let elev = dir.y.clamp(-1.0, 1.0);

    // 1. Atmospheric gradient: horizon haze -> mid-sky temperate blue -> deep zenith.
    let horizon = vec3(0.785, 0.825, 0.845); // blends seamlessly into DistanceFog (0xc7d2d7)
    let mid_sky = vec3(0.435, 0.595, 0.745);
    let zenith = vec3(0.225, 0.395, 0.605);

    let mut sky = if elev <= 0.0 {
        // Below horizon: subtle ground-bounce haze fade.
        horizon.lerp(vec3(0.62, 0.66, 0.68), (-elev * 2.5).clamp(0.0, 1.0))
    } else {
        let t_low = smooth((elev / 0.32).clamp(0.0, 1.0));
        let t_high = smooth(((elev - 0.22) / 0.78).clamp(0.0, 1.0));
        horizon.lerp(mid_sky, t_low).lerp(zenith, t_high)
    };

    // 2. Solar Mie halo + subtle warm disk aligned with DirectionalLight.
    let sun_dot = dir.dot(sun_dir).clamp(-1.0, 1.0);
    let sun_wide = sun_dot.max(0.0).powf(6.0);
    let sun_tight = sun_dot.max(0.0).powf(48.0);
    let sun_disk = smooth(((sun_dot - 0.9982) / 0.0014).clamp(0.0, 1.0));
    sky += vec3(0.20, 0.17, 0.11) * sun_wide * (1.0 - 0.4 * elev.max(0.0))
        + vec3(0.32, 0.28, 0.20) * sun_tight
        + vec3(0.45, 0.42, 0.34) * sun_disk;

    if elev > 0.01 {
        // Curved sky-plane projection prevents horizontal stretching near the horizon.
        let horizon_fade = smooth(((elev - 0.015) / 0.22).clamp(0.0, 1.0));

        // 3. High-altitude cirrus wisps.
        let cirrus_plane = vec3(dir.x, 0.0, dir.z) / (elev + 0.32);
        let cirrus = cirrus_density(cirrus_plane * 1.1) * horizon_fade;
        let cirrus_col = vec3(0.94, 0.95, 0.97).lerp(vec3(1.0, 0.96, 0.89), sun_wide);
        sky = sky.lerp(cirrus_col, cirrus * 0.65);

        // 4. Mid-altitude broken cumulus with sun-directional self-shadowing.
        let cloud_plane = vec3(dir.x, 0.0, dir.z) / (elev + 0.22);
        let p_cloud = cloud_plane * 0.92;
        let density = cumulus_density(p_cloud);
        if density > 0.001 {
            // Sample slightly toward sun_dir to estimate optical thickness & self-shadow.
            let sun_step = vec3(sun_dir.x, 0.0, sun_dir.z).normalize_or_zero() * 0.22;
            let toward_sun = cumulus_density(p_cloud + sun_step);
            let direct_light = (1.0 - (toward_sun - density * 0.35).clamp(0.0, 1.0)).powf(1.25);

            let shadow_col = vec3(0.55, 0.61, 0.68).lerp(horizon, 0.25);
            let lit_col =
                vec3(0.96, 0.96, 0.95).lerp(vec3(1.0, 0.94, 0.84), 0.35 + 0.45 * sun_wide);
            // Forward-scattered silver lining when clouds pass near the sun.
            let silver =
                vec3(0.16, 0.14, 0.10) * sun_dot.max(0.0).powf(12.0) * (1.0 - density * 0.5);
            let cloud_col =
                shadow_col.lerp(lit_col, (0.22 + 0.78 * direct_light).clamp(0.0, 1.0)) + silver;

            // Blend cloud color toward horizon haze at low elevations for realistic aerial perspective.
            let aerial = cloud_col.lerp(horizon, (1.0 - horizon_fade) * 0.65);
            let alpha = (density * horizon_fade).clamp(0.0, 0.96);
            sky = sky.lerp(aerial, alpha);
        }
    }

    sky.clamp(Vec3::ZERO, Vec3::ONE)
}

/// Generate the equirectangular RGBA8 sky dome texture matching `Sphere::mesh().uv(...)`
/// rotated by `-FRAC_PI_2` around X (so world +Y is the north pole at `v = 0`).
pub fn generate_sky_pixels(width: u32, height: u32, sun_dir: Vec3) -> Vec<u8> {
    let mut data = vec![0u8; (width * height * 4) as usize];
    let inv_w = 1.0 / width as f32;
    let inv_h = 1.0 / height as f32;
    for py in 0..height {
        // v = 0 at north pole (+Y), v = 1 at south pole (-Y)
        let v = (py as f32 + 0.5) * inv_h;
        let theta = v * std::f32::consts::PI;
        let sin_t = theta.sin();
        let y = theta.cos();
        for px in 0..width {
            let u = (px as f32 + 0.5) * inv_w;
            let phi = u * std::f32::consts::TAU;
            let dir = vec3(sin_t * phi.cos(), y, -sin_t * phi.sin()).normalize();
            let rgb = sample_sky_rgb(dir, sun_dir);
            // Subtle triangular-like ordered dither to prevent 8-bit sky gradient banding.
            let dither = (hash3(px as i32, py as i32, 7) - 0.5) * (1.0 / 255.0);
            let idx = ((py * width + px) * 4) as usize;
            data[idx] = ((rgb.x + dither).clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 1] = ((rgb.y + dither).clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 2] = ((rgb.z + dither).clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 3] = 255;
        }
    }
    data
}

/// The dome's pixels with the sun at `sun_dir`.
pub fn paint(sun_dir: Vec3) -> Vec<u8> {
    generate_sky_pixels(SKY_WIDTH, SKY_HEIGHT, sun_dir)
}

pub fn build_sky_image(images: &mut Assets<Image>) -> Handle<Image> {
    images.add(sky_image(paint(default_sun_dir())))
}

/// The dome's texture from [`paint`]'s pixels.
pub fn sky_image(pixels: Vec<u8>) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: SKY_WIDTH,
            height: SKY_HEIGHT,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    );
    image.sampler = bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor {
        address_mode_u: bevy::image::ImageAddressMode::Repeat,
        address_mode_v: bevy::image::ImageAddressMode::ClampToEdge,
        mag_filter: bevy::image::ImageFilterMode::Linear,
        min_filter: bevy::image::ImageFilterMode::Linear,
        ..default()
    });
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sky_dome_is_seamless_has_natural_gradient_clouds_and_sun_alignment() {
        let sun = default_sun_dir();
        let w = 128;
        let h = 64;
        let pixels = generate_sky_pixels(w, h, sun);
        let px = |x: u32, y: u32| {
            let i = ((y * w + x) * 4) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2]]
        };

        // 1. Longitude seam (phi = 0 vs phi = TAU and adjacent 1024px texels) must be seamless.
        for row in 4..60 {
            let theta = ((row as f32 + 0.5) / 64.0) * std::f32::consts::PI;
            let sin_t = theta.sin();
            let y = theta.cos();
            let phi_l = (0.5 / SKY_WIDTH as f32) * std::f32::consts::TAU;
            let phi_r = ((SKY_WIDTH as f32 - 0.5) / SKY_WIDTH as f32) * std::f32::consts::TAU;
            let left = sample_sky_rgb(
                vec3(sin_t * phi_l.cos(), y, -sin_t * phi_l.sin()).normalize(),
                sun,
            );
            let right = sample_sky_rgb(
                vec3(sin_t * phi_r.cos(), y, -sin_t * phi_r.sin()).normalize(),
                sun,
            );
            assert!(
                (left - right).abs().max_element() <= 0.04,
                "seam discontinuity at row {row}: {left} vs {right}"
            );
        }

        // 2. Zenith is deeper blue than horizon haze.
        let horizon = sample_sky_rgb(vec3(-1.0, 0.02, 0.0).normalize(), sun);
        let zenith = sample_sky_rgb(Vec3::Y, sun);
        assert!(
            horizon.x > zenith.x + 0.15,
            "horizon={horizon} zenith={zenith}"
        );
        assert!(
            zenith.z > zenith.x + 0.15,
            "zenith should read blue: {zenith}"
        );

        // 3. Sun direction is warmer/brighter than anti-solar direction at same elevation.
        let toward_sun = sample_sky_rgb(sun, sun);
        let away_sun = sample_sky_rgb(vec3(-sun.x, sun.y, -sun.z).normalize(), sun);
        assert!(
            toward_sun.x + toward_sun.y > away_sun.x + away_sun.y + 0.15,
            "toward_sun={toward_sun} away_sun={away_sun}"
        );

        // 4. Cloud variation exists across the upper hemisphere (clear blue + lit cloud pixels).
        let mut blue_sky = 0;
        let mut bright_cloud = 0;
        for y in 2..(h / 2) {
            for x in 0..w {
                let c = px(x, y);
                if c[2] > c[0].saturating_add(30) {
                    blue_sky += 1;
                }
                if c[0] > 195 && c[1] > 195 && c[2] > 195 {
                    bright_cloud += 1;
                }
            }
        }
        assert!(blue_sky > 50, "expected clear sky patches, got {blue_sky}");
        assert!(
            bright_cloud > 30,
            "expected sunlit cloud patches, got {bright_cloud}"
        );
    }
}
