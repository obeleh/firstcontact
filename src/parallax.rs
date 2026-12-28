//! Parallax occlusion mapping on masonry and paving: mortar joints and the
//! gaps between cobbles hide parts of the stones next to them as the view
//! angle changes. High and Native only; the Performance preset keeps flat
//! texture lookups. `FC_PARALLAX=0` turns it off on every preset, for
//! matched benchmark runs.
//!
//! The depth maps are Poly Haven CC0 displacement maps (assets/CREDITS.md),
//! inverted because Bevy reads white as deepest. The fork fades the effect
//! out with distance, so only nearby surfaces pay for the ray march.
use super::scene::Detail;
use bevy::image::{ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::pbr::ParallaxMappingMethod;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use std::collections::HashMap;

/// Parallax materials from the current map: material, base colour texture
/// and the world-space metres one repeat of that texture covers.
#[derive(Resource, Default)]
pub struct Surfaces(pub Vec<(AssetId<StandardMaterial>, &'static str, f32)>);

/// Whether parallax mapping may run at all (`FC_PARALLAX`).
#[derive(Resource)]
pub struct Enabled(pub bool);

/// Ray-march layers at the most grazing view. Steeper views use fewer.
const LAYERS: f32 = 12.;

/// The depth map for a base colour texture and the real depth of its
/// deepest joint, in metres. Kept small: silhouettes stay flat, so deeper
/// relief would show at kerb edges and wall corners.
fn relief(texture: &str) -> Option<(&'static str, f32)> {
    Some(match texture {
        "cobblestone_square.jpg" => ("cobblestone_square-depth.png", 0.02),
        "red_brick_03.jpg" => ("red_brick_03-depth.png", 0.012),
        "large_red_bricks.jpg" => ("large_red_bricks-depth.png", 0.012),
        "old_sandstone_02.jpg" => ("old_sandstone_02-depth.png", 0.015),
        "concrete_pavement_02.jpg" => ("concrete_pavement_02-depth.png", 0.006),
        "grey_roof_tiles.jpg" => ("grey_roof_tiles-depth.png", 0.02),
        _ => return None,
    })
}

/// Bevy's depth scale is relative to one texture repeat.
fn depth_scale(depth: f32, period: f32) -> f32 {
    depth / period
}

pub fn plugin(app: &mut App) {
    app.insert_resource(Enabled(
        std::env::var("FC_PARALLAX").map_or(true, |v| v != "0"),
    ))
    .init_resource::<Surfaces>()
    .add_systems(Update, (apply, mip_depth_maps).chain());
}

#[derive(Default)]
struct Loaded(HashMap<&'static str, Handle<Image>>);

fn apply(
    surfaces: Res<Surfaces>,
    detail: Res<Detail>,
    enabled: Res<Enabled>,
    assets: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut loaded: Local<Loaded>,
) {
    if !(surfaces.is_changed() || detail.is_changed() || enabled.is_changed()) {
        return;
    }
    let on = enabled.0 && *detail != Detail::Performance;
    for &(id, texture, period) in &surfaces.0 {
        let Some((file, depth)) = relief(texture) else {
            continue;
        };
        let Some(mut material) = materials.get_mut(id) else {
            continue;
        };
        if !on {
            material.depth_map = None;
            continue;
        }
        let map = loaded
            .0
            .entry(file)
            .or_insert_with(|| {
                assets
                    .load_builder()
                    .with_settings(|settings: &mut ImageLoaderSettings| {
                        settings.is_srgb = false;
                        settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                            address_mode_u: bevy::image::ImageAddressMode::Repeat,
                            address_mode_v: bevy::image::ImageAddressMode::Repeat,
                            ..ImageSamplerDescriptor::linear()
                        });
                    })
                    .load(file)
            })
            .clone();
        material.depth_map = Some(map);
        material.parallax_depth_scale = depth_scale(depth, period);
        material.max_parallax_layer_count = LAYERS;
        material.parallax_mapping_method = ParallaxMappingMethod::Occlusion;
    }
}

/// PNGs load without mips. The fork samples the mip that matches the
/// pixel footprint, so give each depth map its full chain once it loads.
fn mip_depth_maps(
    materials: Res<Assets<StandardMaterial>>,
    surfaces: Res<Surfaces>,
    mut images: ResMut<Assets<Image>>,
    mut done: Local<std::collections::HashSet<AssetId<Image>>>,
) {
    let pending: std::collections::HashSet<_> = surfaces
        .0
        .iter()
        .filter_map(|(id, _, _)| materials.get(*id)?.depth_map.as_ref().map(Handle::id))
        .filter(|id| !done.contains(id))
        .collect();
    for id in pending {
        // Read first: a mutable borrow would mark the image changed.
        let Some(image) = images.get(id) else {
            continue;
        };
        done.insert(id);
        if image.texture_descriptor.mip_level_count > 1 {
            continue;
        }
        let format = image.texture_descriptor.format;
        if !matches!(format, TextureFormat::R8Unorm | TextureFormat::Rgba8Unorm) {
            warn!("parallax depth map {id:?} is {format:?}; left without mips");
            continue;
        }
        let Some(mut image) = images.get_mut(id) else {
            continue;
        };
        let (w, h) = (image.width(), image.height());
        let Some(mut data) = image.data.take() else {
            continue;
        };
        // Bevy expands greyscale PNGs to RGBA. Only red is sampled.
        if format == TextureFormat::Rgba8Unorm {
            data = data.as_chunks::<4>().0.iter().map(|p| p[0]).collect();
            image.texture_descriptor.format = TextureFormat::R8Unorm;
        }
        let (mips, count) = r8_mips(&data, w, h);
        if std::env::var_os("FC_TEXTURE_LOG").is_some() {
            info!("parallax depth map {id:?} {w}x{h} bytes={}", mips.len());
        }
        image.data = Some(mips);
        image.texture_descriptor.mip_level_count = count;
    }
}

/// A box-filtered mip chain for a single-channel image, base level first.
fn r8_mips(base: &[u8], width: u32, height: u32) -> (Vec<u8>, u32) {
    assert_eq!(base.len(), (width * height) as usize);
    let mut out = base.to_vec();
    let mut prev = base.to_vec();
    let (mut w, mut h, mut count) = (width, height, 1);
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut next = Vec::with_capacity((nw * nh) as usize);
        for y in 0..nh {
            for x in 0..nw {
                let at = |dx: u32, dy: u32| {
                    prev[((y * 2 + dy).min(h - 1) * w + (x * 2 + dx).min(w - 1)) as usize] as u32
                };
                next.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
            }
        }
        out.extend_from_slice(&next);
        prev = next;
        (w, h, count) = (nw, nh, count + 1);
    }
    (out, count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r8_mips_average_down_to_one_texel() {
        // Left half deep, right half flush: every level keeps the mean.
        let base: Vec<u8> = (0..16 * 8)
            .map(|i| if i % 16 < 8 { 255 } else { 0 })
            .collect();
        let (mips, count) = r8_mips(&base, 16, 8);
        assert_eq!(count, 5);
        assert_eq!(mips.len(), 16 * 8 + 8 * 4 + 4 * 2 + 2 + 1);
        assert_eq!(&mips[16 * 8..16 * 8 + 4], &[255, 255, 255, 255]);
        assert_eq!(*mips.last().unwrap(), 128);
    }

    /// Each depth map ships beside its colour texture, is credited, and
    /// is an 8-bit greyscale PNG, so only one channel stays resident.
    #[test]
    fn every_depth_map_ships_with_its_credit() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let credits = std::fs::read_to_string(assets.join("CREDITS.md")).unwrap();
        for texture in crate::map_art::FILES.iter().map(|f| f.0) {
            let Some((file, depth)) = relief(texture) else {
                continue;
            };
            let png = std::fs::read(assets.join(file)).unwrap_or_else(|_| panic!("{file}"));
            // IHDR colour type 0: greyscale, bit depth 8.
            assert_eq!((png[24], png[25]), (8, 0), "{file}");
            assert!(credits.contains(file), "{file} is credited");
            // Silhouettes stay flat, so deeper joints would show at edges.
            assert!(depth <= 0.02, "{file}");
        }
    }

    /// Performance pays nothing; High and Native get the depth maps, also
    /// after a switch in the settings during a match.
    #[test]
    fn depth_maps_follow_the_graphics_preset() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<StandardMaterial>()
            .insert_resource(Detail::High)
            .insert_resource(Enabled(true))
            .init_resource::<Surfaces>()
            .add_systems(Update, apply);
        // Hold the handles, as the spawned meshes do, so the assets stay alive.
        let mut materials = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
        let handles = [(); 2].map(|_| materials.add(StandardMaterial::default()));
        let [cobbles, plaster] = handles.each_ref().map(Handle::id);
        app.insert_resource(Surfaces(vec![
            (cobbles, "cobblestone_square.jpg", 2.4),
            (plaster, "clay_plaster.jpg", 3.0),
        ]));
        let depth = |app: &App, id| {
            let material = app
                .world()
                .resource::<Assets<StandardMaterial>>()
                .get(id)
                .unwrap();
            material
                .depth_map
                .is_some()
                .then_some(material.parallax_depth_scale)
        };
        app.update();
        let scale = depth(&app, cobbles).expect("cobbles get relief on High");
        assert!(
            (scale - 0.02 / 2.4).abs() < 1e-6,
            "2 cm joints over a 2.4 m repeat"
        );
        assert_eq!(depth(&app, plaster), None, "no depth map for plaster");

        *app.world_mut().resource_mut::<Detail>() = Detail::Performance;
        app.update();
        assert_eq!(depth(&app, cobbles), None, "Performance pays nothing");

        *app.world_mut().resource_mut::<Detail>() = Detail::Native;
        app.update();
        assert!(depth(&app, cobbles).is_some());

        app.insert_resource(Enabled(false));
        app.update();
        assert_eq!(depth(&app, cobbles), None, "FC_PARALLAX=0");
    }
}
