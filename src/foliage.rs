//! Coverage-preserving foliage mipmaps and canopy material tuning (Issues #57, #40).
//!
//! glTF PNG foliage textures (such as `fir.glb`'s `fir_tree_01_twig`) load with a
//! single mip level (`mip_level_count = 1`). At gameplay distances, sampling a
//! 1024x1024 pine-needle alpha mask without mipmaps causes most screen pixels to
//! land in the transparent gaps between thin needles, turning dense canopies into
//! bare branches and scattered dark specks. Generating a coverage-preserving alpha
//! mip pyramid and keeping upward-lit normals on undersides keeps tree leaves
//! clearly visible from below, at eye level, and at distance.

use super::*;
use bevy::image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::render::render_resource::TextureFormat;
use std::collections::{HashMap, HashSet};

const COVERAGE_BOOST: f32 = 1.08;

/// Build a full RGBA8 mipmap chain (mip 0 down to 1x1) whose alpha channel is
/// scaled per mip level to preserve mip-0 alpha-test coverage at `cutoff`.
pub fn generate_coverage_preserving_mips(
    rgba: &[u8],
    width: u32,
    height: u32,
    cutoff: f32,
) -> (Vec<u8>, u32) {
    assert_eq!(rgba.len(), (width as usize) * (height as usize) * 4);
    let cutoff = cutoff.clamp(0.02, 0.95);
    let target_coverage = {
        let total = (width as usize * height as usize).max(1);
        let pass = rgba
            .chunks_exact(4)
            .filter(|px| (px[3] as f32 / 255.0) >= cutoff)
            .count();
        pass as f32 / total as f32
    };

    let mut out = Vec::with_capacity((rgba.len() * 4) / 3 + 16);
    out.extend_from_slice(rgba);

    let mut prev = rgba.to_vec();
    let mut mw = width;
    let mut mh = height;
    let mut mip_count = 1u32;

    while mw > 1 || mh > 1 {
        let nw = (mw / 2).max(1);
        let nh = (mh / 2).max(1);
        let mut next_rgb = Vec::with_capacity((nw * nh * 3) as usize);
        let mut next_a = Vec::with_capacity((nw * nh) as usize);

        for y in 0..nh {
            let sy0 = (y * 2).min(mh - 1);
            let sy1 = (y * 2 + 1).min(mh - 1);
            for x in 0..nw {
                let sx0 = (x * 2).min(mw - 1);
                let sx1 = (x * 2 + 1).min(mw - 1);
                let coords = [(sx0, sy0), (sx1, sy0), (sx0, sy1), (sx1, sy1)];

                let mut w_sum = 0.0f32;
                let mut r_w = 0.0f32;
                let mut g_w = 0.0f32;
                let mut b_w = 0.0f32;
                let mut r_avg = 0.0f32;
                let mut g_avg = 0.0f32;
                let mut b_avg = 0.0f32;
                let mut a_sum = 0.0f32;

                for (sx, sy) in coords {
                    let i = ((sy * mw + sx) * 4) as usize;
                    let r = prev[i] as f32;
                    let g = prev[i + 1] as f32;
                    let b = prev[i + 2] as f32;
                    let a = prev[i + 3] as f32 / 255.0;
                    r_avg += r;
                    g_avg += g;
                    b_avg += b;
                    a_sum += a;
                    if a > 0.01 {
                        w_sum += a;
                        r_w += r * a;
                        g_w += g * a;
                        b_w += b * a;
                    }
                }

                let (r, g, b) = if w_sum > 1e-4 {
                    (r_w / w_sum, g_w / w_sum, b_w / w_sum)
                } else {
                    (r_avg * 0.25, g_avg * 0.25, b_avg * 0.25)
                };
                next_rgb.push(r.round().clamp(0.0, 255.0) as u8);
                next_rgb.push(g.round().clamp(0.0, 255.0) as u8);
                next_rgb.push(b.round().clamp(0.0, 255.0) as u8);
                next_a.push(a_sum * 0.25);
            }
        }

        // Scale alpha on this mip level so alpha-test coverage stays consistent with mip 0.
        let scale = if target_coverage > 0.01 && nw >= 4 && nh >= 4 {
            let desired = (target_coverage * COVERAGE_BOOST).min(0.95);
            let mut lo = 0.5f32;
            let mut hi = 4.5f32;
            for _ in 0..12 {
                let mid = 0.5 * (lo + hi);
                let pass = next_a
                    .iter()
                    .filter(|&&a| (a * mid).min(1.0) >= cutoff)
                    .count();
                let cov = pass as f32 / next_a.len() as f32;
                if cov < desired {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            0.5 * (lo + hi)
        } else {
            1.0
        };

        let mut next = Vec::with_capacity((nw * nh * 4) as usize);
        for (idx, &a) in next_a.iter().enumerate() {
            next.push(next_rgb[idx * 3]);
            next.push(next_rgb[idx * 3 + 1]);
            next.push(next_rgb[idx * 3 + 2]);
            next.push(((a * scale).clamp(0.0, 1.0) * 255.0).round() as u8);
        }

        out.extend_from_slice(&next);
        prev = next;
        mw = nw;
        mh = nh;
        mip_count += 1;
    }

    (out, mip_count)
}

/// Build a full RGBA8 box-filtered mipmap chain (mip 0 down to 1x1) for opaque
/// lit textures (bushes, walls, distant facades) so trilinear + anisotropic
/// filtering eliminates texture shimmering in motion (Issue #29).
pub fn generate_opaque_mips(rgba: &[u8], width: u32, height: u32) -> (Vec<u8>, u32) {
    assert_eq!(rgba.len(), (width as usize) * (height as usize) * 4);
    let mut out = Vec::with_capacity((rgba.len() * 4) / 3 + 16);
    out.extend_from_slice(rgba);

    let mut prev = rgba.to_vec();
    let mut mw = width;
    let mut mh = height;
    let mut mip_count = 1u32;

    while mw > 1 || mh > 1 {
        let nw = (mw / 2).max(1);
        let nh = (mh / 2).max(1);
        let mut next = Vec::with_capacity((nw * nh * 4) as usize);
        for y in 0..nh {
            let sy0 = (y * 2).min(mh - 1);
            let sy1 = (y * 2 + 1).min(mh - 1);
            for x in 0..nw {
                let sx0 = (x * 2).min(mw - 1);
                let sx1 = (x * 2 + 1).min(mw - 1);
                let coords = [(sx0, sy0), (sx1, sy0), (sx0, sy1), (sx1, sy1)];
                let mut sum = [0u32; 4];
                for (sx, sy) in coords {
                    let i = ((sy * mw + sx) * 4) as usize;
                    for ch in 0..4 {
                        sum[ch] += prev[i + ch] as u32;
                    }
                }
                for s in sum {
                    next.push(((s + 2) / 4) as u8);
                }
            }
        }
        out.extend_from_slice(&next);
        prev = next;
        mw = nw;
        mh = nh;
        mip_count += 1;
    }

    (out, mip_count)
}

pub fn tune_foliage_material(mat: &mut StandardMaterial) -> Option<(Handle<Image>, f32)> {
    let AlphaMode::Mask(cutoff) = mat.alpha_mode else {
        return None;
    };
    let tuned_cutoff = cutoff.min(0.18);
    mat.alpha_mode = AlphaMode::Mask(tuned_cutoff);
    // Render both sides of leaf/twig cards (never backface-cull from underneath),
    // and keep the upward-facing normal so looking straight up through a sunlit
    // canopy reads as lit foliage instead of black silhouettes against the sky.
    // Undersides already get the full sunlight, so Bevy's `diffuse_transmission`
    // only darkens them: it moves a share of the front light to a back lobe.
    // With transmitted shadows the crown blocks that lobe, and without them
    // light leaks through whole trees. Measured on the Range and Waldau in
    // December 2026: every view stayed the same or got darker.
    mat.cull_mode = None;
    mat.double_sided = false;
    mat.base_color_texture.clone().map(|h| (h, tuned_cutoff))
}

#[derive(Component)]
pub(super) struct MeadowGrass;

type BladeCandidate = (
    &'static MeshMaterial3d<StandardMaterial>,
    Option<&'static bevy::gltf::GltfMaterialName>,
    Has<MeadowGrass>,
);

/// Thin blades flicker between fully covered and empty pixels with a hard mask.
/// Blend the filtered blade edges after generating the coverage-preserving mips.
/// Castle's grass ground texture also has a mask and must stay depth-writing.
pub(super) fn grass_coverage(
    added: Query<BladeCandidate, Added<MeshMaterial3d<StandardMaterial>>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (handle, name, meadow) in &added {
        if (meadow || name.is_some_and(|n| n.eq_ignore_ascii_case("Oat grass")))
            && let Some(mut mat) = materials.get_mut(&handle.0)
            && matches!(mat.alpha_mode, AlphaMode::Mask(_))
        {
            mat.alpha_mode = AlphaMode::Blend;
        }
    }
}

#[derive(Resource, Default)]
pub struct ProcessedFoliage {
    materials: HashSet<AssetId<StandardMaterial>>,
    images: HashSet<AssetId<Image>>,
}

/// Different scenes from one GLB can finish on separate frames. Bevy
/// replaces assets under the same IDs on the second load. Forget the
/// previous work on a load, but never on our own Modified messages.
pub(super) fn asset_changes<A: Asset>(
    events: &mut MessageReader<AssetEvent<A>>,
    processed: &mut HashSet<AssetId<A>>,
) -> bool {
    let mut dirty = false;
    for event in events.read() {
        match event {
            AssetEvent::LoadedWithDependencies { id } => {
                processed.remove(id);
                dirty = true;
            }
            AssetEvent::Added { .. } | AssetEvent::Modified { .. } => dirty = true,
            AssetEvent::Removed { id } => {
                processed.remove(id);
            }
            AssetEvent::Unused { .. } => {}
        }
    }
    dirty
}

pub fn enhance_foliage(
    device: Option<Res<bevy::render::renderer::RenderDevice>>,
    mut processed: ResMut<ProcessedFoliage>,
    mut stream: ResMut<texture_stream::Stream>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    sky: Res<scene::SkyTexture>,
    (mut mat_events, mut img_events): (
        MessageReader<AssetEvent<StandardMaterial>>,
        MessageReader<AssetEvent<Image>>,
    ),
) {
    let bc = device.is_some_and(|d| {
        d.features()
            .contains(bevy::render::settings::WgpuFeatures::TEXTURE_COMPRESSION_BC)
    });
    let mut dirty = sky.is_changed();
    dirty |= asset_changes(&mut mat_events, &mut processed.materials);
    dirty |= asset_changes(&mut img_events, &mut processed.images);
    if !dirty {
        return;
    }

    let mut pending_images: Vec<(Handle<Image>, Option<f32>)> = Vec::new();
    // Both the generated dome and custom map skies are unlit, but the
    // rifle samples their mip levels according to the surface roughness.
    if images.contains(&sky.active) && !processed.images.contains(&sky.active.id()) {
        pending_images.push((sky.active.clone(), None));
    }
    let mat_ids: Vec<AssetId<StandardMaterial>> = materials
        .iter()
        .filter(|(id, mat)| {
            !mat.unlit
                && mat.base_color_texture.as_ref().is_some_and(|tex| {
                    !processed.materials.contains(id) || !processed.images.contains(&tex.id())
                })
        })
        .map(|(id, _)| id)
        .collect();

    for id in mat_ids {
        if let Some(mut mat) = materials.get_mut(id) {
            if let Some((tex, cutoff)) = tune_foliage_material(&mut mat) {
                if images.contains(&tex) {
                    processed.materials.insert(id);
                    pending_images.push((tex, Some(cutoff)));
                }
            } else if let Some(tex) = &mat.base_color_texture {
                // Filter the authored grain and packed surface maps with the
                // albedo. Otherwise they sparkle when the rifle moves.
                let maps = [
                    Some(tex),
                    mat.normal_map_texture.as_ref(),
                    mat.metallic_roughness_texture.as_ref(),
                    mat.occlusion_texture.as_ref(),
                ];
                if maps.into_iter().flatten().all(|map| images.contains(map)) {
                    processed.materials.insert(id);
                    pending_images
                        .extend(maps.into_iter().flatten().map(|map| (map.clone(), None)));
                }
            } else {
                processed.materials.insert(id);
            }
        }
    }

    for (tex, cutoff) in pending_images {
        let img_id = tex.id();
        if !processed.images.insert(img_id) {
            continue;
        }
        let Some(mut img) = images.get_mut(&tex) else {
            continue;
        };
        if img.texture_descriptor.mip_level_count > 1 {
            continue;
        }
        if !matches!(
            img.texture_descriptor.format,
            TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm
        ) {
            continue;
        }
        let w = img.width();
        let h = img.height();
        if w < 64 || h < 64 {
            continue;
        }
        let Some(ref data) = img.data else {
            continue;
        };
        if data.len() != (w as usize) * (h as usize) * 4 {
            continue;
        }
        let existing = match &img.sampler {
            ImageSampler::Descriptor(d) => d.clone(),
            ImageSampler::Default => ImageSamplerDescriptor::linear(),
        };
        img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            mag_filter: ImageFilterMode::Linear,
            min_filter: ImageFilterMode::Linear,
            mipmap_filter: ImageFilterMode::Linear,
            anisotropy_clamp: existing.anisotropy_clamp.max(scene::TEXTURE_ANISOTROPY),
            ..existing
        });
        if cutoff.is_none() && stream.start(bc, &tex, &mut img) {
            continue;
        }
        let data = img.data.as_ref().unwrap();
        let (mips, mip_count) = match cutoff {
            Some(c) => generate_coverage_preserving_mips(data, w, h, c),
            None => generate_opaque_mips(data, w, h),
        };
        img.data = Some(mips);
        img.texture_descriptor.mip_level_count = mip_count;
    }
}

/// Affects only the renderer's scene root. The map transform and any trunk
/// collider stay at the authored position, as does each plant's pivot.
#[derive(Component)]
pub(super) struct WindSway {
    rest: Quat,
    strength: f32,
    phase: f32,
    at_rest: bool,
    wind_tick: i64,
}

impl WindSway {
    pub fn new(pose: Transform, strength: f32) -> Self {
        Self {
            rest: pose.rotation,
            strength,
            phase: pose.translation.x * 0.36 + pose.translation.z * 0.21,
            at_rest: true,
            wind_tick: -1,
        }
    }

    fn rotation(&self, time: f32, weight: f32) -> Quat {
        let t = time * 1.65 + self.phase;
        let gust = (time * 0.44 + self.phase * 0.43).sin() * 0.32 + 0.68;
        let tilt = self.strength * weight * gust;
        Quat::from_rotation_z(t.sin() * tilt)
            * Quat::from_rotation_x((t * 0.73 + 0.8).sin() * (tilt * 0.55))
            * self.rest
    }
}

fn wind_weight(distance_squared: f32) -> f32 {
    // Smoothstep in squared distance avoids a square root per scene instance.
    let t = ((distance_squared - 16. * 16.) / (52. * 52. - 16. * 16.)).clamp(0., 1.);
    1. - t * t * (3. - 2. * t)
}

// The GLB primitive is a child of the planted node. Its parent owns the
// ground pivot and world-space offset used to phase neighbouring clusters.
// The oats and wall moss share a material, so identify the mesh instead.
pub(super) fn find_oats(
    mut commands: Commands,
    meshes: Query<(&bevy::gltf::GltfMeshName, &ChildOf), Added<bevy::gltf::GltfMeshName>>,
    roots: Query<&Transform, Without<WindSway>>,
) {
    for (mesh, node) in &meshes {
        if mesh.starts_with("Wild oats ")
            && let Ok(pose) = roots.get(node.parent())
        {
            commands
                .entity(node.parent())
                .insert(WindSway::new(*pose, 0.065));
        }
    }
}

pub(super) fn sway(
    time: Res<Time>,
    player: Res<Player>,
    mut plants: Query<(&mut Transform, &mut WindSway)>,
) {
    let eye = player.eye();
    let time = time.elapsed_secs();
    for (mut transform, mut wind) in &mut plants {
        let d2 = eye.distance_squared(transform.translation);
        let weight = wind_weight(d2);
        if weight == 0. {
            if !wind.at_rest {
                transform.rotation = wind.rest;
                wind.at_rest = true;
            }
        } else {
            // Stagger distant updates by plant. Use absolute time, so coming
            // back into range never has to catch up on missed rotations.
            let tick = (time * 30. + wind.phase.rem_euclid(1.)).floor() as i64;
            if d2 > 24. * 24. && !wind.at_rest && wind.wind_tick == tick {
                continue;
            }
            if wind.wind_tick != tick {
                wind.wind_tick = tick;
            }
            transform.rotation = wind.rotation(time, weight);
            if wind.at_rest {
                wind.at_rest = false;
            }
        }
    }
}

use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
const CANOPY_GLOW: Handle<Shader> =
    bevy::asset::uuid_handle!("7fce83d4-0dd2-4c22-9295-442d0ffd040f");

/// Generated canopy meshes have no glTF material name.
#[derive(Component)]
pub(super) struct Canopy;

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Glow {
    source: AssetId<StandardMaterial>,
}

impl MaterialExtension for Glow {
    fn fragment_shader() -> ShaderRef {
        CANOPY_GLOW.into()
    }
}

type GlowingCanopy = ExtendedMaterial<StandardMaterial, Glow>;

pub(super) fn glow_plugin(app: &mut App) {
    if std::env::var("FC_FOLIAGE_GLOW").as_deref() == Ok("0") {
        return;
    }
    app.add_plugins(MaterialPlugin::<GlowingCanopy>::default())
        .add_systems(
            Update,
            glow_canopies
                .after(enhance_foliage)
                .after(scene::matte_converted_scenery),
        );
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            CANOPY_GLOW.id(),
            Shader::from_wesl(include_str!("foliage_glow.wesl"), "foliage_glow.wesl"),
        )
        .expect("static shader UUID");
}

type CanopyCandidate = (
    Entity,
    &'static MeshMaterial3d<StandardMaterial>,
    Option<&'static bevy::gltf::GltfMaterialName>,
    Has<Canopy>,
);
type PendingCanopy = Or<(
    Added<MeshMaterial3d<StandardMaterial>>,
    Added<bevy::gltf::GltfMaterialName>,
    With<Canopy>,
)>;

fn glow_canopies(
    mut commands: Commands,
    canopies: Query<CanopyCandidate, PendingCanopy>,
    mut events: MessageReader<AssetEvent<StandardMaterial>>,
    sources: Res<Assets<StandardMaterial>>,
    mut glowing: ResMut<Assets<GlowingCanopy>>,
) {
    let changes: HashSet<_> = events
        .read()
        .filter_map(|event| match event {
            AssetEvent::Modified { id } => Some(*id),
            _ => None,
        })
        .collect();
    if !changes.is_empty() {
        let dirty: Vec<_> = glowing
            .iter()
            .filter(|(_, mat)| changes.contains(&mat.extension.source))
            .map(|(id, mat)| (id, mat.extension.source))
            .collect();
        for (id, source) in dirty {
            if let Some(base) = sources.get(source) {
                glowing.get_mut(id).unwrap().base.clone_from(base);
            }
        }
    }

    // Every placement of a source material uses the same extended handle.
    // The entities own it so it can be freed when the map is unloaded.
    let mut palette = HashMap::new();
    for (entity, source, name, marked) in &canopies {
        if !marked
            && !name.is_some_and(|name| {
                matches!(
                    name.0.as_str(),
                    "fir_tree_01_twig" | "spruce" | "bough" | "hazel"
                )
            })
        {
            continue;
        }
        let Some(base) = sources.get(&source.0) else {
            if !marked {
                commands.entity(entity).insert(Canopy);
            }
            continue;
        };
        if base.unlit || !matches!(base.alpha_mode, AlphaMode::Mask(_)) {
            continue;
        }
        let source_id = source.id();
        let handle = palette.entry(source_id).or_insert_with(|| {
            let existing = glowing
                .iter()
                .find_map(|(id, mat)| (mat.extension.source == source_id).then_some(id));
            existing
                .and_then(|id| glowing.get_strong_handle(id))
                .unwrap_or_else(|| {
                    glowing.add(ExtendedMaterial {
                        base: base.clone(),
                        extension: Glow { source: source_id },
                    })
                })
        });
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert((
                super::instances::Source(source.0.clone()),
                MeshMaterial3d(handle.clone()),
            ));
    }
}

const WIND: Handle<Shader> = bevy::asset::uuid_handle!("71bade05-d18e-4672-b128-89230620a0f4");

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub(super) struct HedgeWind {}

impl MaterialExtension for HedgeWind {
    fn vertex_shader() -> ShaderRef {
        WIND.into()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        WIND.into()
    }
}

pub(super) type Hedge = ExtendedMaterial<StandardMaterial, HedgeWind>;

// The depth and normal prepass shades every leaf again for SSAO. Keep
// that detail up close. At a distance draw the same wind-bent leaves once
// for the camera, with their ordinary shadow and lighting passes.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub(super) struct FarWind {}

impl MaterialExtension for FarWind {
    fn enable_prepass() -> bool {
        false
    }

    fn vertex_shader() -> ShaderRef {
        WIND.into()
    }

    fn prepass_vertex_shader() -> ShaderRef {
        // Directional and point shadow maps also use this shader.
        WIND.into()
    }

    fn specialize(
        _pipeline: &bevy::pbr::MaterialExtensionPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialExtensionKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        if let Some(fragment) = &mut descriptor.fragment {
            // The prepass textures contain the surface behind this leaf.
            // Shade with the leaf's own normal and direct shadows.
            fragment.shader_defs.retain(|d| {
                d != &"LOAD_PREPASS_NORMALS".into() && d != &"SCREEN_SPACE_AMBIENT_OCCLUSION".into()
            });
        }
        Ok(())
    }
}

pub(super) type FarHedge = ExtendedMaterial<StandardMaterial, FarWind>;

pub(super) fn far_hedge_material() -> FarHedge {
    ExtendedMaterial {
        base: hedge_material().base,
        extension: FarWind {},
    }
}

pub(super) fn wind_plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Hedge>::default());
    if scene::Detail::High.apple_high() {
        app.add_plugins(MaterialPlugin::<FarHedge>::default());
    }
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            WIND.id(),
            Shader::from_wesl(include_str!("hedge.wesl"), "hedge.wesl"),
        )
        .expect("static shader UUID");
}

// All bundled privet LODs have the same double-sided vertex-colour finish.
pub(super) fn hedge_material() -> Hedge {
    ExtendedMaterial {
        base: StandardMaterial {
            double_sided: true,
            cull_mode: None,
            perceptual_roughness: 0.96,
            reflectance: 0.145,
            ..default()
        },
        extension: HedgeWind {},
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canopy_glow_shares_the_tuned_surface_and_skips_bark() {
        let mut app = App::new();
        app.init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<GlowingCanopy>>()
            .add_message::<AssetEvent<StandardMaterial>>()
            .add_systems(Update, glow_canopies);
        let mut material = StandardMaterial {
            alpha_mode: AlphaMode::Mask(0.5),
            ..default()
        };
        tune_foliage_material(&mut material);
        let source = app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .add(material);
        let spawn = |app: &mut App, name: &str| {
            app.world_mut()
                .spawn((
                    MeshMaterial3d(source.clone()),
                    bevy::gltf::GltfMaterialName(name.into()),
                ))
                .id()
        };
        let foliage = spawn(&mut app, "spruce");
        let bark = spawn(&mut app, "bark");
        app.update();
        let second = spawn(&mut app, "spruce");
        app.update();
        let world = app.world();
        let first = world.get::<MeshMaterial3d<GlowingCanopy>>(foliage).unwrap();
        assert_eq!(
            first.id(),
            world
                .get::<MeshMaterial3d<GlowingCanopy>>(second)
                .unwrap()
                .id()
        );
        assert!(
            world
                .get::<MeshMaterial3d<StandardMaterial>>(bark)
                .is_some()
        );
        assert!(
            world
                .get::<MeshMaterial3d<StandardMaterial>>(foliage)
                .is_none()
        );
        let base = &world
            .resource::<Assets<GlowingCanopy>>()
            .get(first.id())
            .unwrap()
            .base;
        assert_eq!(base.alpha_mode, AlphaMode::Mask(0.18));
        assert_eq!(base.cull_mode, None);
        assert!(!base.double_sided);
    }

    #[test]
    fn wind_fades_smoothly_and_restores_the_authored_rotation() {
        let rest = Transform::from_rotation(Quat::from_rotation_y(0.42));
        let wind = WindSway::new(rest, 0.018);
        assert_eq!(wind_weight(16. * 16.), 1.);
        assert_eq!(wind_weight(52. * 52.), 0.);
        assert!(wind_weight(24. * 24.) > wind_weight(40. * 40.));
        assert_eq!(wind.rotation(4., 0.), rest.rotation);
        assert_ne!(wind.rotation(4., 1.), wind.rotation(5., 1.));
        assert!(wind.rotation(4., 1.).angle_between(rest.rotation) < 0.025);
    }

    #[test]
    fn coverage_preserving_mips_prevent_thin_needles_from_disappearing_at_distance() {
        // Synthetic 128x128 pine-needle mask: 2px-wide green needles every 8px (~25% coverage).
        let w = 128u32;
        let h = 128u32;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let on_needle = (x % 8) < 2;
                rgba[i] = 74;
                rgba[i + 1] = 104;
                rgba[i + 2] = 52;
                rgba[i + 3] = if on_needle { 245 } else { 0 };
            }
        }
        let cutoff = 0.18;
        let (mips, mip_count) = generate_coverage_preserving_mips(&rgba, w, h, cutoff);
        assert_eq!(mip_count, 8); // 128, 64, 32, 16, 8, 4, 2, 1

        // Verify byte length matches exact mip pyramid size.
        let mut expected_bytes = 0usize;
        let mut mw = w;
        let mut mh = h;
        for _ in 0..mip_count {
            expected_bytes += (mw * mh * 4) as usize;
            mw = (mw / 2).max(1);
            mh = (mh / 2).max(1);
        }
        assert_eq!(mips.len(), expected_bytes);

        // Verify mip 1..=4 preserve visible needle coverage (>= 20%) and green color.
        let mut offset = 0usize;
        mw = w;
        mh = h;
        for level in 0..5 {
            let len = (mw * mh * 4) as usize;
            let slice = &mips[offset..offset + len];
            let pass = slice
                .chunks_exact(4)
                .filter(|px| (px[3] as f32 / 255.0) >= cutoff)
                .count();
            let cov = pass as f32 / (mw * mh) as f32;
            assert!(
                cov >= 0.20,
                "mip {level} ({mw}x{mh}) lost foliage coverage: {cov:.3}"
            );
            // Green channel remains dominant on opaque pixels (no black halo bleed).
            for px in slice.chunks_exact(4).filter(|px| px[3] >= 46) {
                assert!(
                    px[1] > px[0] && px[1] > px[2],
                    "bad needle RGB at mip {level}: {px:?}"
                );
            }
            offset += len;
            mw = (mw / 2).max(1);
            mh = (mh / 2).max(1);
        }
    }

    #[test]
    fn foliage_material_tuning_disables_backface_culling_and_keeps_upward_lit_undersides() {
        let mut mat = StandardMaterial {
            alpha_mode: AlphaMode::Mask(0.5),
            cull_mode: Some(bevy::render::render_resource::Face::Back),
            double_sided: true,
            base_color_texture: Some(Handle::default()),
            ..default()
        };
        let (_, cutoff) = tune_foliage_material(&mut mat).expect("masked foliage material");
        assert!(cutoff <= 0.18);
        assert_eq!(mat.cull_mode, None);
        assert!(!mat.double_sided);
    }

    #[test]
    fn only_blade_cards_blend_over_the_depth_writing_ground() {
        let mut world = World::new();
        let mut materials = Assets::<StandardMaterial>::default();
        for (name, meadow) in [
            ("Oat grass", false),
            ("mp06_grass_hirez2.rsb", false),
            ("", true),
        ] {
            let handle = materials.add(StandardMaterial {
                alpha_mode: AlphaMode::Mask(0.18),
                ..default()
            });
            let mut entity = world.spawn((
                MeshMaterial3d(handle),
                bevy::gltf::GltfMaterialName(name.into()),
            ));
            if meadow {
                entity.insert(MeadowGrass);
            }
        }
        world.insert_resource(materials);
        Schedule::default()
            .add_systems(grass_coverage)
            .run(&mut world);
        for (handle, name) in world
            .query::<(
                &MeshMaterial3d<StandardMaterial>,
                &bevy::gltf::GltfMaterialName,
            )>()
            .iter(&world)
        {
            let mode = world
                .resource::<Assets<StandardMaterial>>()
                .get(&handle.0)
                .unwrap()
                .alpha_mode;
            assert_eq!(
                mode,
                if name.starts_with("mp06") {
                    AlphaMode::Mask(0.18)
                } else {
                    AlphaMode::Blend
                }
            );
        }
    }

    #[test]
    fn opaque_mipmaps_filter_high_frequency_patterns_to_reduce_distant_shimmering() {
        let w = 64u32;
        let h = 64u32;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let v = if (x + y) % 2 == 0 { 240u8 } else { 20u8 };
                rgba[i] = v;
                rgba[i + 1] = v;
                rgba[i + 2] = v;
                rgba[i + 3] = 255;
            }
        }
        let (mips, mip_count) = generate_opaque_mips(&rgba, w, h);
        assert_eq!(mip_count, 7); // 64, 32, 16, 8, 4, 2, 1
        // Mip 1 (32x32) averages alternating 240/20 texels cleanly to 130 (zero aliasing).
        let mip1_start = (w * h * 4) as usize;
        assert_eq!(mips[mip1_start], 130);
        assert_eq!(mips[mip1_start + 3], 255);
    }
}
