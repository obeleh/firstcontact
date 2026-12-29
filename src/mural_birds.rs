//! The bird mural over the side wall of Joe's Garage (#552): four ornate
//! birds among falling leaves on teal paint, each with a long cast shadow.
//!
//! `scripts/make-embassy-bird-mural.py` draws it. The picture carries the
//! shade of the brick joints; a second UV channel in metres repeats the
//! relief of the same bricks, so the paint never lies on a smooth wall. It
//! has no lettering.

use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

const PICTURE: &[u8] = include_bytes!("../assets/embassy-bird-mural.jpg");
const BRICKS: &[u8] = include_bytes!("../assets/embassy-bird-mural-normal.png");

/// The picture, and the normal map of one metre of its brickwork.
pub(super) fn images() -> (Image, Image) {
    (
        load(PICTURE, true, ImageAddressMode::ClampToEdge),
        load(BRICKS, false, ImageAddressMode::Repeat),
    )
}

fn load(bytes: &[u8], srgb: bool, edge: ImageAddressMode) -> Image {
    let rgba = image::load_from_memory(bytes)
        .expect("a bundled mural image decodes")
        .into_rgba8();
    let (width, height) = rgba.dimensions();
    let (data, mips) = super::super::foliage::generate_opaque_mips(rgba.as_raw(), width, height);
    let mut image = Image::new_uninit(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        if srgb {
            TextureFormat::Rgba8UnormSrgb
        } else {
            TextureFormat::Rgba8Unorm
        },
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = mips;
    image.data = Some(data);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: edge,
        address_mode_v: edge,
        anisotropy_clamp: 8,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::Vec2;

    /// Joe's Garage's west face on Embassy.
    const WALL: Vec2 = Vec2::new(15.98, 7.96);

    #[test]
    fn the_picture_fits_the_wall_and_shows_birds_on_teal() {
        let art = image::load_from_memory(PICTURE).unwrap().into_rgb8();
        let (w, h) = art.dimensions();
        assert!((w as f32 / h as f32 / (WALL.x / WALL.y) - 1.).abs() < 0.01);
        assert!(w as f32 / WALL.x > 200., "{w} px");
        let share = |f: fn(&[u8; 3]) -> bool| {
            art.pixels().filter(|p| f(&p.0)).count() as f32 / (w * h) as f32
        };
        let teal = share(|&[r, _, b]| b as i32 > r as i32 + 15);
        let warm = share(|&[r, _, b]| r as i32 > b as i32 + 60);
        assert!(teal > 0.4, "{teal}");
        assert!(warm > 0.15, "{warm}");
    }

    #[test]
    fn bricks_show_through_the_paint() {
        let (picture, bricks) = images();
        for image in [&picture, &bricks] {
            assert!(image.texture_descriptor.mip_level_count > 9);
        }
        let n = (bricks.width() * bricks.height()) as usize;
        let data = bricks.data.unwrap();
        let tilted = data.chunks(4).take(n).filter(|p| p[2] < 250).count();
        assert!(tilted > n / 10, "{tilted} of {n}");
    }
}
