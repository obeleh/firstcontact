//! Lettered signs such as street names (#521).
//!
//! A map sign is a flat quad that shows a line of text in a small built-in
//! 5x7 pixel font: dark green-black letters on the cream of the street-name
//! boards. Shop fascias with a `style` are lettered by `lettering.rs`
//! instead (#814). Textures are drawn in code from data in the source tree.

use crate::sim::maps::SignData;
use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageSampler};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// The street-name boards' cream, in sRGB.
const PAPER: u32 = 0xe5dcc0;
/// The lamp posts' dark green-black, the street names' letters.
const INK: u32 = 0x1d2622;
/// Glyph cells in font pixels: 5 wide plus a 1-pixel gap, 7 tall.
const GLYPH_W: u32 = 5;
const GLYPH_H: u32 = 7;
const ADVANCE: u32 = GLYPH_W + 1;
/// Texels per font pixel, so letters keep crisp edges when filtered.
const TEXEL: u32 = 4;

/// Spawns `sign` as a child of the map's visuals.
pub(super) fn spawn(
    commands: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    assets: &AssetServer,
    sign: &SignData,
) {
    let size = Vec2::from_array(sign.size);
    let (paper, ink) = (sign.paper.unwrap_or(PAPER), sign.ink.unwrap_or(INK));
    let texture = assets.add(match sign.style {
        Some(style) => {
            let (w, h, data) =
                super::lettering::board(style, &sign.text, size.x / size.y, paper, ink);
            let mut image = Image::new(
                Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                data,
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::RENDER_WORLD,
            );
            image.sampler = ImageSampler::linear();
            image
        }
        None => sign_image(&sign.text, size.x / size.y, paper, ink),
    });
    let material = materials.add(StandardMaterial {
        base_color_texture: Some(texture),
        perceptual_roughness: 0.9,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Rectangle::from_size(size))),
        MeshMaterial3d(material),
        Transform::from_translation(Vec3::from_array(sign.pos))
            .with_rotation(Quat::from_rotation_y(sign.yaw)),
    ));
}

/// The 5x7 glyph for `c`: seven rows, top first, with bit 4 the left
/// column. Characters without a glyph come out blank.
pub(super) fn glyph(c: u8) -> [u8; 7] {
    match c {
        b'A' => [0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        b'B' => [0x1e, 0x11, 0x11, 0x1e, 0x11, 0x11, 0x1e],
        b'C' => [0x0e, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0e],
        b'D' => [0x1e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1e],
        b'E' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x1f],
        b'F' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x10],
        b'G' => [0x0e, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0f],
        b'H' => [0x11, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        b'I' => [0x0e, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0e],
        b'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0c],
        b'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        b'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1f],
        b'M' => [0x11, 0x1b, 0x15, 0x15, 0x11, 0x11, 0x11],
        b'N' => [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
        b'O' => [0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        b'P' => [0x1e, 0x11, 0x11, 0x1e, 0x10, 0x10, 0x10],
        b'Q' => [0x0e, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0d],
        b'R' => [0x1e, 0x11, 0x11, 0x1e, 0x14, 0x12, 0x11],
        b'S' => [0x0f, 0x10, 0x10, 0x0e, 0x01, 0x01, 0x1e],
        b'T' => [0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        b'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        b'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0a, 0x04],
        b'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0a],
        b'X' => [0x11, 0x11, 0x0a, 0x04, 0x0a, 0x11, 0x11],
        b'Y' => [0x11, 0x11, 0x0a, 0x04, 0x04, 0x04, 0x04],
        b'Z' => [0x1f, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1f],
        b'0' => [0x0e, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0e],
        b'1' => [0x04, 0x0c, 0x04, 0x04, 0x04, 0x04, 0x0e],
        b'2' => [0x0e, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1f],
        b'3' => [0x1f, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0e],
        b'4' => [0x02, 0x06, 0x0a, 0x12, 0x1f, 0x02, 0x02],
        b'5' => [0x1f, 0x10, 0x1e, 0x01, 0x01, 0x11, 0x0e],
        b'6' => [0x06, 0x08, 0x10, 0x1e, 0x11, 0x11, 0x0e],
        b'7' => [0x1f, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        b'8' => [0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e],
        b'9' => [0x0e, 0x11, 0x11, 0x0f, 0x01, 0x02, 0x0c],
        b'&' => [0x0c, 0x12, 0x14, 0x08, 0x15, 0x12, 0x0d],
        b'\'' => [0x04, 0x04, 0x08, 0x00, 0x00, 0x00, 0x00],
        _ => [0; 7],
    }
}

/// Draws `text` in `ink` centred on a `paper` face whose width is `aspect`
/// times its height. The letters fill the middle 7/11 of the height, or less
/// when a long line must shrink to fit the width with a margin.
fn sign_image(text: &str, aspect: f32, paper: u32, ink: u32) -> Image {
    let (w, h, pixels) = sign_pixels(text, aspect);
    let rgba = |c: u32| [(c >> 16) as u8, (c >> 8) as u8, c as u8, 0xff];
    let (paper, ink) = (rgba(paper), rgba(ink));
    let mut data = Vec::with_capacity(pixels.len() * 4);
    for inked in pixels {
        data.extend_from_slice(if inked { &ink } else { &paper });
    }
    let mut image = Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

/// The face as a `w` by `h` grid of texels, row by row from the top: true
/// where a letter's ink is.
fn sign_pixels(text: &str, aspect: f32) -> (u32, u32, Vec<bool>) {
    // Tall posters have room to stack words. Keep street names and other
    // landscape signs on one line.
    let lines: Vec<_> = if aspect < 1. {
        text.split_whitespace().collect()
    } else {
        vec![text]
    };
    let width = |line: &str| line.len().max(1) as u32 * ADVANCE - 1;
    let line_w = lines.iter().map(|line| width(line)).max().unwrap_or(1);
    let pitch = GLYPH_H + 4;
    let block_h = lines.len().max(1) as u32 * pitch - 4;
    let rows = (block_h + 4).max(((line_w + 2 * GLYPH_W) as f32 / aspect).ceil() as u32);
    let cols = ((rows as f32 * aspect).round() as u32).max(line_w + 2);
    let (w, h) = (cols * TEXEL, rows * TEXEL);
    let mut pixels = vec![false; (w * h) as usize];
    for (row, line) in lines.iter().enumerate() {
        let left = (cols - width(line)) / 2;
        let top = (rows - block_h) / 2 + row as u32 * pitch;
        for (i, c) in line.bytes().enumerate() {
            let rows_of = glyph(c);
            for (gy, bits) in rows_of.iter().enumerate() {
                for gx in 0..GLYPH_W {
                    if bits >> (GLYPH_W - 1 - gx) & 1 == 0 {
                        continue;
                    }
                    let (fx, fy) = (left + i as u32 * ADVANCE + gx, top + gy as u32);
                    for ty in 0..TEXEL {
                        let row = (fy * TEXEL + ty) * w;
                        for tx in 0..TEXEL {
                            pixels[(row + fx * TEXEL + tx) as usize] = true;
                        }
                    }
                }
            }
        }
    }
    (w, h, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads back the font-pixel grid a sign drew, one string per row.
    fn rows(text: &str, aspect: f32) -> Vec<String> {
        let (w, h, pixels) = sign_pixels(text, aspect);
        (0..h / TEXEL)
            .map(|fy| {
                (0..w / TEXEL)
                    .map(|fx| {
                        let i = (fy * TEXEL + TEXEL / 2) * w + fx * TEXEL + TEXEL / 2;
                        if pixels[i as usize] { '#' } else { '.' }
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn a_sign_spells_its_text_on_a_face_of_the_signs_shape() {
        let grid = rows("HI", 3.);
        let inked: Vec<_> = grid.iter().filter(|r| r.contains('#')).collect();
        assert_eq!(inked.len(), 7, "{grid:#?}");
        // H's crossbar, the gap, then I's stem.
        assert_eq!(inked[3].trim_matches('.'), "#####...#", "{grid:#?}");
        assert_eq!(grid[0].len(), grid.len() * 3);
    }

    #[test]
    fn narrow_posters_stack_and_center_each_word() {
        let grid = rows("NO SIGNS ALLOWED", 0.45);
        let words: Vec<_> = grid
            .split(|row| !row.contains('#'))
            .filter(|word| !word.is_empty())
            .collect();
        assert_eq!(words.len(), 3);
        for word in words {
            assert_eq!(word.len(), GLYPH_H as usize);
            let left = word.iter().filter_map(|row| row.find('#')).min().unwrap();
            let right = word.iter().filter_map(|row| row.rfind('#')).max().unwrap();
            assert!(left.abs_diff(grid[0].len() - right - 1) <= 1);
        }
    }

    #[test]
    fn a_line_sits_in_the_middle_of_the_face() {
        // M and T both ink their full width, so the ink spans the line.
        let grid = rows("MAIN STREET", 3.);
        let first = grid.iter().filter_map(|r| r.find('#')).min().unwrap();
        let last = grid.iter().filter_map(|r| r.rfind('#')).max().unwrap();
        let right = grid[0].len() - 1 - last;
        assert!(first.abs_diff(right) <= 1, "{grid:#?}");
        let top = grid.iter().position(|r| r.contains('#')).unwrap();
        let bottom = grid.len() - 1 - grid.iter().rposition(|r| r.contains('#')).unwrap();
        assert!(top.abs_diff(bottom) <= 1, "{grid:#?}");
    }

    #[test]
    fn a_long_line_fits_inside_the_face() {
        let grid = rows("MAIN STREET", 3.);
        for row in &grid {
            assert!(!row.starts_with('#') && !row.ends_with('#'), "{grid:#?}");
        }
        assert_eq!(grid.iter().filter(|r| r.contains('#')).count(), 7);
    }

    #[test]
    fn every_valid_sign_character_has_a_glyph() {
        for c in (b'A'..=b'Z').chain(b'0'..=b'9').chain(*b"&'") {
            assert_ne!(glyph(c), [0; 7], "{}", c as char);
        }
        assert_eq!(glyph(b' '), [0; 7]);
    }

    #[test]
    fn a_sign_draws_in_its_own_paper_and_ink() {
        let image = sign_image("SUE YOO & ASSOCIATES", 6., 0x1f3a2e, 0xd8b45a);
        let data = image.data.unwrap();
        let mut texels: Vec<_> = data.chunks(4).map(|t| [t[0], t[1], t[2], t[3]]).collect();
        texels.sort();
        texels.dedup();
        assert_eq!(
            texels,
            [[0x1f, 0x3a, 0x2e, 0xff], [0xd8, 0xb4, 0x5a, 0xff]],
            "only the board's green and the gold letters"
        );
    }
}
