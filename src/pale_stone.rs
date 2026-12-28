//! Pale weathered ashlar for the Embassy building (#773).
//!
//! The catalog has one block-masonry photo, a warm sandstone. A material tint
//! only multiplies, so turning tan into white that way would amplify the blue
//! channel about elevenfold, noise included. Instead the client derives a
//! desaturated copy of the loaded sandstone once and gives it to the
//! `PALE_STONE` material. No new art ships and the wire catalog is unchanged.
//!
//! Runs before `foliage::enhance_foliage`, which streams catalog textures and
//! replaces their pixels with a small preview, so the copy sees the full photo
//! in the frame it arrives. The derived image has no asset path: it is never
//! streamed, and the foliage pass gives it a filtered mip chain.
use super::*;
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// Mean colour of the derived stone, in sRGB.
/// Slightly warm, so blue sky fill in shade does not turn it grey.
const TONE: [f32; 3] = [222., 213., 192.];
/// Share of the photo's brightness variation kept: joints and weathering.
const CONTRAST: f32 = 0.85;

/// The sandstone texture the Embassy stone is derived from, and the material
/// that waits for it. Removed once the copy is installed.
#[derive(Resource)]
pub struct PaleStone {
    pub source: Handle<Image>,
    pub material: Handle<StandardMaterial>,
}

/// Desaturate RGBA8 sRGB pixels around [`TONE`], keeping relative brightness.
pub fn bleach(rgba: &[u8]) -> Vec<u8> {
    let luma = |p: &[u8; 4]| 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32;
    let pixels = rgba.as_chunks::<4>().0;
    let count = pixels.len().max(1) as f32;
    let mean = (pixels.iter().map(luma).sum::<f32>() / count).max(1.);
    let mut out = Vec::with_capacity(rgba.len());
    for p in pixels {
        let gain = 1. + CONTRAST * (luma(p) / mean - 1.);
        for c in TONE {
            out.push((c * gain).round().clamp(0., 255.) as u8);
        }
        out.push(p[3]);
    }
    out
}

pub fn apply(
    mut commands: Commands,
    state: Option<Res<PaleStone>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(state) = state else {
        return;
    };
    let Some(source) = images.get(&state.source) else {
        return;
    };
    let format = source.texture_descriptor.format;
    let (w, h) = (source.width(), source.height());
    let len = w as usize * h as usize * 4;
    // A streamed source shows a 128 px preview until its filtered levels are
    // ready. Wait for a level that still shows the blocks clearly.
    let Some(data) = source.data.as_ref().filter(|d| d.len() >= len) else {
        return;
    };
    if w < 512
        || !matches!(
            format,
            TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm
        )
    {
        return;
    }
    let mut image = Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        bleach(&data[..len]),
        format,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        anisotropy_clamp: scene::TEXTURE_ANISOTROPY,
        ..ImageSamplerDescriptor::linear()
    });
    let stone = images.add(image);
    if let Some(mut material) = materials.get_mut(&state.material) {
        material.base_color_texture = Some(stone);
    }
    commands.remove_resource::<PaleStone>();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bleached_sandstone_is_pale_and_neutral_but_keeps_its_joints() {
        let rgba = std::fs::read("assets/old_sandstone_02.jpg").unwrap();
        let photo = image::load_from_memory(&rgba).unwrap().into_rgba8();
        let pale = bleach(photo.as_raw());
        assert_eq!(pale.len(), photo.as_raw().len());
        let mean = |px: &[u8], c: usize| {
            px.as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[c] as f64)
                .sum::<f64>()
                / (px.len() / 4) as f64
        };
        let (r, g, b) = (mean(&pale, 0), mean(&pale, 1), mean(&pale, 2));
        // The photo is tan: blue far below red. The stone is near white.
        assert!(mean(photo.as_raw(), 2) < 0.6 * mean(photo.as_raw(), 0));
        assert!(b > 0.84 * r && g > 0.93 * r, "{r} {g} {b}");
        assert!((190. ..=225.).contains(&g), "{g}");
        // Joints stay visibly darker than the block faces.
        let mut luma: Vec<u8> = pale.as_chunks::<4>().0.iter().map(|p| p[1]).collect();
        luma.sort_unstable();
        let pct = |q: f64| luma[((luma.len() - 1) as f64 * q) as usize] as f64;
        assert!(pct(0.5) - pct(0.02) > 25., "{} {}", pct(0.02), pct(0.5));
        // Alpha is untouched.
        assert!(pale.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    }

    #[test]
    fn a_flat_photo_becomes_the_flat_stone_tone() {
        let px = [120u8, 90, 40, 255].repeat(16);
        let pale = bleach(&px);
        for p in pale.as_chunks::<4>().0 {
            assert_eq!(&p[..3], &[222, 213, 192]);
        }
    }
}
