//! Procedural normal and roughness maps for building masonry, asphalt,
//! painted metal, and rifle finishes (Issue #31).
//!
//! Derives tangent-space normal maps and glTF-convention roughness maps
//! (`G` = roughness multiplier, `B` = 1.0 preserving `metallic`) directly from
//! loaded opaque surface textures, and applies a subtle seamless brushed
//! gunmetal normal/roughness finish to untextured metallic rifle parts.

use super::*;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::collections::{HashMap, HashSet};

/// Derive a tangent-space normal map (`Rgba8Unorm`) and a glTF metallic-roughness
/// map (`Rgba8Unorm`: `G` = roughness factor in `[0.74, 1.0]`, `B` = `255`) from
/// an RGBA8 base color texture using a 3x3 Sobel luminance gradient.
pub fn derive_normal_and_roughness(
    rgba: &[u8],
    width: u32,
    height: u32,
    strength: f32,
) -> (Vec<u8>, Vec<u8>, u32, u32) {
    assert_eq!(rgba.len(), (width as usize) * (height as usize) * 4);
    // Downsample very large textures to <= 512 on the longest edge so startup stays fast.
    let step = (width.max(height) / 512).max(1);
    let out_w = (width / step).max(1);
    let out_h = (height / step).max(1);

    let mut luma = vec![0.0f32; (out_w * out_h) as usize];
    for y in 0..out_h {
        let sy = (y * step).min(height - 1);
        for x in 0..out_w {
            let sx = (x * step).min(width - 1);
            let i = ((sy * width + sx) * 4) as usize;
            let r = rgba[i] as f32 / 255.0;
            let g = rgba[i + 1] as f32 / 255.0;
            let b = rgba[i + 2] as f32 / 255.0;
            luma[(y * out_w + x) as usize] = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        }
    }

    let sample = |x: i32, y: i32| -> f32 {
        let wx = x.rem_euclid(out_w as i32) as u32;
        let wy = y.rem_euclid(out_h as i32) as u32;
        luma[(wy * out_w + wx) as usize]
    };

    let mut normal_rgba = vec![0u8; (out_w * out_h * 4) as usize];
    let mut rough_rgba = vec![0u8; (out_w * out_h * 4) as usize];

    for y in 0..out_h {
        let yi = y as i32;
        for x in 0..out_w {
            let xi = x as i32;
            let tl = sample(xi - 1, yi - 1);
            let t = sample(xi, yi - 1);
            let tr = sample(xi + 1, yi - 1);
            let l = sample(xi - 1, yi);
            let c = sample(xi, yi);
            let r = sample(xi + 1, yi);
            let bl = sample(xi - 1, yi + 1);
            let b = sample(xi, yi + 1);
            let br = sample(xi + 1, yi + 1);

            let dx = (tr + 2.0 * r + br) - (tl + 2.0 * l + bl);
            let dy = (bl + 2.0 * b + br) - (tl + 2.0 * t + tr);
            let n = Vec3::new(-dx * strength, -dy * strength, 1.0).normalize();

            let idx = ((y * out_w + x) * 4) as usize;
            normal_rgba[idx] = ((n.x * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            normal_rgba[idx + 1] = ((n.y * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            normal_rgba[idx + 2] = ((n.z * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            normal_rgba[idx + 3] = 255;

            // Darker crevices/mortar joints are slightly rougher (1.0), raised faces slightly smoother (0.76).
            let rough_mul = (1.0 - c * 0.24).clamp(0.74, 1.0);
            rough_rgba[idx] = 255;
            rough_rgba[idx + 1] = (rough_mul * 255.0).round() as u8;
            rough_rgba[idx + 2] = 255; // Preserve material's metallic factor
            rough_rgba[idx + 3] = 255;
        }
    }

    (normal_rgba, rough_rgba, out_w, out_h)
}

/// Seamless `128x128` brushed parkerized gunmetal normal & roughness textures for
/// untextured metallic rifle parts.
pub fn build_gunmetal_pixels(size: u32) -> (Vec<u8>, Vec<u8>) {
    let mut height = vec![0.0f32; (size * size) as usize];
    for y in 0..size {
        let fy = y as f32 / size as f32 * std::f32::consts::TAU;
        for x in 0..size {
            let fx = x as f32 / size as f32 * std::f32::consts::TAU;
            // Fine anisotropic horizontal brush streaks + subtle bead-blasted grain.
            let streak =
                (fy * 23.0 + (fx * 2.0).sin() * 0.35).sin() * 0.35 + (fy * 41.0 + 1.3).cos() * 0.25;
            let hash = {
                let mut n = (x as i32)
                    .wrapping_mul(374_761_393)
                    .wrapping_add((y as i32).wrapping_mul(668_265_263));
                n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
                ((n ^ (n >> 16)) as u32 & 0xff) as f32 / 255.0 - 0.5
            };
            height[(y * size + x) as usize] = (0.5 + streak * 0.18 + hash * 0.22).clamp(0.0, 1.0);
        }
    }
    let mut fake_rgba = vec![0u8; (size * size * 4) as usize];
    for (i, &h) in height.iter().enumerate() {
        let v = (h * 255.0).round() as u8;
        fake_rgba[i * 4] = v;
        fake_rgba[i * 4 + 1] = v;
        fake_rgba[i * 4 + 2] = v;
        fake_rgba[i * 4 + 3] = 255;
    }
    let (norm, rough, _, _) = derive_normal_and_roughness(&fake_rgba, size, size, 0.85);
    (norm, rough)
}

/// Seamless `128x128` woven ripstop tactical fabric normal & roughness textures
/// for untextured matte soldier uniforms, vest straps, sleeves, and gloves (Issue #32).
pub fn build_fabric_pixels(size: u32) -> (Vec<u8>, Vec<u8>) {
    let mut height = vec![0.0f32; (size * size) as usize];
    for y in 0..size {
        let fy = y as f32 / size as f32 * std::f32::consts::TAU;
        for x in 0..size {
            let fx = x as f32 / size as f32 * std::f32::consts::TAU;
            // Ripstop cross-hatch weave + subtle cloth fold undulation.
            let warp = (fx * 32.0).sin() * 0.16;
            let weft = (fy * 32.0).sin() * 0.16;
            let rip_x = if (x % 16) == 0 { 0.14 } else { 0.0 };
            let rip_y = if (y % 16) == 0 { 0.14 } else { 0.0 };
            let fold = (fx * 2.0 + fy * 3.0).sin() * 0.14 + (fx * 3.0 - fy * 2.0).cos() * 0.10;
            height[(y * size + x) as usize] =
                (0.5 + warp + weft + rip_x + rip_y + fold).clamp(0.0, 1.0);
        }
    }
    let mut fake_rgba = vec![0u8; (size * size * 4) as usize];
    for (i, &h) in height.iter().enumerate() {
        let v = (h * 255.0).round() as u8;
        fake_rgba[i * 4] = v;
        fake_rgba[i * 4 + 1] = v;
        fake_rgba[i * 4 + 2] = v;
        fake_rgba[i * 4 + 3] = 255;
    }
    let (norm, rough, _, _) = derive_normal_and_roughness(&fake_rgba, size, size, 0.72);
    (norm, rough)
}

pub(super) fn make_linear_map_image(
    rgba: &[u8],
    width: u32,
    height: u32,
    address_u: ImageAddressMode,
    address_v: ImageAddressMode,
) -> Image {
    let (mips, mip_count) = foliage::generate_opaque_mips(rgba, width, height);
    // Image::new checks the data against the base level only.
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba.to_vec(),
        TextureFormat::Rgba8Unorm,
        default(),
    );
    image.data = Some(mips);
    image.texture_descriptor.mip_level_count = mip_count;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: address_u,
        address_mode_v: address_v,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: scene::TEXTURE_ANISOTROPY,
        ..default()
    });
    image
}

#[derive(Resource, Default)]
pub struct SurfaceMaps {
    processed_materials: HashSet<AssetId<StandardMaterial>>,
    pub(super) derived_maps: HashMap<AssetId<Image>, (Handle<Image>, Handle<Image>)>,
    gunmetal: Option<(Handle<Image>, Handle<Image>)>,
    fabric: Option<(Handle<Image>, Handle<Image>)>,
}

#[allow(clippy::too_many_arguments)]
pub fn enhance_surfaces(
    mut state: ResMut<SurfaceMaps>,
    stream: Res<texture_stream::Stream>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut mat_events: MessageReader<AssetEvent<StandardMaterial>>,
    mut img_events: MessageReader<AssetEvent<Image>>,
    map_details: Query<(&MeshMaterial3d<StandardMaterial>, &ChildOf)>,
    detail_layers: Query<(), With<scene::DetailLayer>>,
) {
    // Reattach the cached maps if a second scene replaced the material.
    let mut dirty = foliage::asset_changes(&mut mat_events, &mut state.processed_materials);
    for ev in img_events.read() {
        if matches!(ev, AssetEvent::Added { .. } | AssetEvent::Modified { .. }) {
            dirty = true;
        }
    }
    if !dirty {
        return;
    }

    let gunmetal = state
        .gunmetal
        .get_or_insert_with(|| {
            let (n_px, r_px) = build_gunmetal_pixels(128);
            let n = images.add(make_linear_map_image(
                &n_px,
                128,
                128,
                ImageAddressMode::Repeat,
                ImageAddressMode::Repeat,
            ));
            let r = images.add(make_linear_map_image(
                &r_px,
                128,
                128,
                ImageAddressMode::Repeat,
                ImageAddressMode::Repeat,
            ));
            (n, r)
        })
        .clone();

    let fabric = state
        .fabric
        .get_or_insert_with(|| {
            let (n_px, r_px) = build_fabric_pixels(128);
            let n = images.add(make_linear_map_image(
                &n_px,
                128,
                128,
                ImageAddressMode::Repeat,
                ImageAddressMode::Repeat,
            ));
            let r = images.add(make_linear_map_image(
                &r_px,
                128,
                128,
                ImageAddressMode::Repeat,
                ImageAddressMode::Repeat,
            ));
            (n, r)
        })
        .clone();

    let candidates: Vec<AssetId<StandardMaterial>> = materials
        .iter()
        .filter(|(id, mat)| {
            !state.processed_materials.contains(id)
                && !mat.unlit
                && matches!(mat.alpha_mode, AlphaMode::Opaque)
                && mat.normal_map_texture.is_none()
        })
        .map(|(id, _)| id)
        .collect();
    // Map decorations are sized by scaling a unit mesh, so a kit finish
    // would stretch across the whole part: brushed metal turned car glass
    // into rippling water and ripstop striped stone plinths.
    let decorations: HashSet<AssetId<StandardMaterial>> = map_details
        .iter()
        .filter(|(_, parent)| detail_layers.contains(parent.parent()))
        .map(|(material, _)| material.id())
        .collect();

    for mat_id in candidates {
        let (base_tex, metallic, roughness) = match materials.get(mat_id) {
            Some(m) => (
                m.base_color_texture.clone(),
                m.metallic,
                m.perceptual_roughness,
            ),
            None => continue,
        };

        // 1. Untextured kit materials: metallic rifle hardware gets brushed gunmetal;
        // matte soldier uniforms/vests/gloves get ripstop fabric weave.
        if base_tex.is_none() {
            if !decorations.contains(&mat_id)
                && let Some(mut mat) = materials.get_mut(mat_id)
            {
                if metallic >= 0.35 {
                    mat.normal_map_texture = Some(gunmetal.0.clone());
                    if mat.metallic_roughness_texture.is_none() {
                        mat.metallic_roughness_texture = Some(gunmetal.1.clone());
                    }
                } else if metallic < 0.1 && roughness >= 0.75 {
                    mat.normal_map_texture = Some(fabric.0.clone());
                    if mat.metallic_roughness_texture.is_none() && !is_matte(&mat) {
                        mat.metallic_roughness_texture = Some(fabric.1.clone());
                    }
                }
            }
            state.processed_materials.insert(mat_id);
            continue;
        }

        // 2. Textured opaque surfaces (masonry, asphalt, painted metal, concrete, wood).
        let Some(tex_handle) = base_tex else {
            continue;
        };
        let tex_id = tex_handle.id();
        if stream.pending(tex_id) {
            continue;
        }
        let pair = if let Some(cached) = state.derived_maps.get(&tex_id) {
            Some(cached.clone())
        } else {
            let extracted = images.get(&tex_handle).and_then(|img| {
                if !matches!(
                    img.texture_descriptor.format,
                    TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm
                ) {
                    return None;
                }
                let w = img.width();
                let h = img.height();
                if w < 64 || h < 64 {
                    return None;
                }
                let data = img.data.as_ref()?;
                let mip0_len = (w as usize) * (h as usize) * 4;
                if data.len() < mip0_len {
                    return None;
                }
                let (addr_u, addr_v) = match &img.sampler {
                    ImageSampler::Descriptor(d) => (d.address_mode_u, d.address_mode_v),
                    ImageSampler::Default => (ImageAddressMode::Repeat, ImageAddressMode::Repeat),
                };
                Some((data[..mip0_len].to_vec(), w, h, addr_u, addr_v))
            });
            let Some((mip0, w, h, addr_u, addr_v)) = extracted else {
                // Image may still be loading asynchronously; wait for its AssetEvent::Added.
                continue;
            };
            // Keep noisy soil subdued and emphasize relief across mortar joints.
            let strength = match tex_handle
                .path()
                .and_then(|p| p.path().file_name())
                .and_then(|n| n.to_str())
            {
                Some("fc-ground.jpg" | "fc-track.jpg") => 0.86,
                // Granite's crystal grain is colour, not relief: at full
                // strength every fleck became a pit and the stone read as foam.
                Some("temple-granite.jpg") => 0.25,
                Some("cracked_concrete_wall.jpg" | "concrete_pavement_02.jpg") => 1.16,
                Some(
                    "brick.jpg"
                    | "large_red_bricks.jpg"
                    | "red_brick_03.jpg"
                    | "old_sandstone_02.jpg",
                ) => 1.85,
                _ => 1.45,
            };
            let (n_px, r_px, nw, nh) = derive_normal_and_roughness(&mip0, w, h, strength);
            let n_h = images.add(make_linear_map_image(&n_px, nw, nh, addr_u, addr_v));
            let r_h = images.add(make_linear_map_image(&r_px, nw, nh, addr_u, addr_v));
            state
                .derived_maps
                .insert(tex_id, (n_h.clone(), r_h.clone()));
            Some((n_h, r_h))
        };

        if let Some((n_h, r_h)) = pair
            && let Some(mut mat) = materials.get_mut(mat_id)
        {
            mat.normal_map_texture = Some(n_h);
            if mat.metallic_roughness_texture.is_none() && !is_matte(&mat) {
                mat.metallic_roughness_texture = Some(r_h);
            }
            state.processed_materials.insert(mat_id);
        }
    }
}

/// Ground and grass keep their flat roughness (#809). A map derived from
/// the colour texture would make the bright, flat parts glossier.
fn is_matte(material: &StandardMaterial) -> bool {
    material.reflectance <= scene::MATTE_REFLECTANCE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derived_normal_and_roughness_maps_add_relief_at_masonry_joints_and_preserve_metallic() {
        // Synthetic 64x64 brick pattern with dark mortar joints.
        let w = 64u32;
        let h = 64u32;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let mortar = (y % 16) < 2 || (x % 32) < 2;
                let v = if mortar { 45u8 } else { 190u8 };
                let i = ((y * w + x) * 4) as usize;
                rgba[i] = v;
                rgba[i + 1] = v;
                rgba[i + 2] = v;
                rgba[i + 3] = 255;
            }
        }
        let (norm, rough, nw, nh) = derive_normal_and_roughness(&rgba, w, h, 1.5);
        assert_eq!((nw, nh), (64, 64));
        // Flat brick center has upright normal ~(128, 128, 255) and smoother roughness than mortar.
        let center = ((8 * w + 16) * 4) as usize;
        assert!((norm[center] as i32 - 128).abs() <= 2);
        assert!((norm[center + 1] as i32 - 128).abs() <= 2);
        assert!(norm[center + 2] >= 250);
        // Mortar edge has strong horizontal/vertical normal deflection and higher roughness.
        let edge = ((2 * w + 16) * 4) as usize;
        assert!(
            (norm[edge + 1] as i32 - 128).abs() > 20,
            "expected mortar edge relief"
        );
        // The top-left pixel sits in the mortar joint.
        let mortar_px = 0;
        assert!(
            rough[mortar_px + 1] > rough[center + 1],
            "mortar should be rougher than brick face"
        );
        assert_eq!(
            rough[center + 2],
            255,
            "blue channel must preserve metallic factor"
        );
    }

    #[test]
    fn gunmetal_maps_have_valid_dimensions_and_subtle_brushed_variation() {
        let (norm, rough) = build_gunmetal_pixels(128);
        assert_eq!(norm.len(), 128 * 128 * 4);
        assert_eq!(rough.len(), 128 * 128 * 4);
        let min_z = norm.chunks_exact(4).map(|p| p[2]).min().unwrap();
        assert!(
            min_z > 180,
            "gunmetal normals should stay subtle and upward-facing: {min_z}"
        );
        assert!(rough.chunks_exact(4).all(|p| p[2] == 255));
    }

    #[test]
    fn derived_maps_carry_their_full_mip_chain() {
        let (norm, _) = build_fabric_pixels(128);
        let image = make_linear_map_image(
            &norm,
            128,
            128,
            ImageAddressMode::Repeat,
            ImageAddressMode::Repeat,
        );
        assert_eq!(image.texture_descriptor.mip_level_count, 8);
        let texels: usize = (0..8).map(|level| (128usize >> level).pow(2)).sum();
        assert_eq!(image.data.unwrap().len(), texels * 4);
    }

    #[test]
    fn tactical_fabric_maps_have_valid_ripstop_weave_and_matte_roughness() {
        let (norm, rough) = build_fabric_pixels(128);
        assert_eq!(norm.len(), 128 * 128 * 4);
        assert_eq!(rough.len(), 128 * 128 * 4);
        let min_z = norm.chunks_exact(4).map(|p| p[2]).min().unwrap();
        let min_rough = rough.chunks_exact(4).map(|p| p[1]).min().unwrap();
        assert!(
            min_z > 180,
            "fabric normals should stay subtle and upward-facing: {min_z}"
        );
        assert!(
            min_rough >= 180,
            "uniform fabric should stay matte: {min_rough}"
        );
    }
}
