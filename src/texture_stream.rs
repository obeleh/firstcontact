//! Map albedo residency. Keep the CPU mip chain available for a fast turn;
//! only the selected suffix is resident in the renderer. The original handle
//! stays stable for materials shared by many meshes.
use super::*;
use bevy::camera::{primitives::Aabb, visibility::VisibleEntities};
use bevy::image::{ImageAddressMode, ImageSampler};
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use std::any::TypeId;
use std::collections::{HashMap, HashSet};
#[path = "bc4.rs"]
mod bc4;
type Id = AssetId<Image>;
const MIB: usize = 1024 * 1024;
const FLOOR: u32 = 512;

struct Prepared {
    full: Vec<u8>,
    base: Vec<u8>,
    normal: Image,
    rough: Image,
}

// Bevy reconstructs Z for two-component normal maps. Encode every mip
// on the existing worker, including the padded 2x2 and 1x1 tail blocks.
fn compact_normal(image: &mut Image, bc: bool) {
    use bevy::render::render_resource::TextureFormat;
    let data = image.data.take().unwrap();
    if !bc {
        image.texture_descriptor.format = TextureFormat::Rg8Unorm;
        image.data = Some(
            data.as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1]])
                .collect(),
        );
        return;
    }
    let mut bytes = Vec::with_capacity(data.len() / 4 + 32);
    let mut source = data.as_chunks::<4>().0;
    let mut side = image.width() as usize;
    for _ in 0..image.texture_descriptor.mip_level_count {
        let (level, rest) = source.split_at(side * side);
        for y in (0..side).step_by(4) {
            for x in (0..side).step_by(4) {
                let block = std::array::from_fn(|i| {
                    level[(y + i / 4).min(side - 1) * side + (x + i % 4).min(side - 1)]
                });
                bytes.extend_from_slice(&bc4::encode(&block, 0));
                bytes.extend_from_slice(&bc4::encode(&block, 1));
            }
        }
        source = rest;
        side = (side / 2).max(1);
    }
    image.texture_descriptor.format = TextureFormat::Bc5RgUnorm;
    image.data = Some(bytes);
}

fn prepare(
    bc: bool,
    data: Vec<u8>,
    size: u32,
    address: (ImageAddressMode, ImageAddressMode),
) -> Prepared {
    let (n, r, w, h) = surfaces::derive_normal_and_roughness(&data, size, size, 1.45);
    let linear = |px: &[u8]| surfaces::make_linear_map_image(px, w, h, address.0, address.1);
    let (full, _) = foliage::generate_opaque_mips(&data, size, size);
    let base = full[full.len() - bytes(FLOOR)..].to_vec();
    let mut normal = linear(&n);
    compact_normal(&mut normal, bc);
    Prepared {
        full,
        base,
        normal,
        rough: linear(&r),
    }
}

fn bytes(edge: u32) -> usize {
    // Sum of square RGBA8 levels down to one texel (power of two).
    (4 * edge as usize * edge as usize - 1) / 3 * 4
}
fn install(image: &mut Image, size: u32, data: Vec<u8>) {
    image.texture_descriptor.size.width = size;
    image.texture_descriptor.size.height = size;
    image.texture_descriptor.mip_level_count = size.ilog2() + 1;
    image.data = Some(data);
}

struct Entry {
    size: u32,
    task: Option<Task<Prepared>>,
    // The alternate level set. Swapping reuses the allocation on rapid turns.
    alternate: Vec<u8>,
    full: bool,
    distance: f32,
}

#[derive(Resource)]
pub(super) struct Stream {
    entries: HashMap<Id, Entry>,
    budget: usize,
    trace: bool,
    frames: u32,
    settled: bool,
}

impl Default for Stream {
    fn default() -> Self {
        let mb = std::env::var("FC_TEXTURE_MIB")
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(96);
        Self {
            entries: default(),
            budget: mb.saturating_mul(MIB),
            trace: std::env::var_os("FC_TEXTURE_LOG").is_some(),
            frames: 0,
            settled: false,
        }
    }
}

impl Stream {
    /// Whether any texture is still being prepared.
    pub fn busy(&self) -> bool {
        self.entries.values().any(|e| e.task.is_some())
    }
    pub fn pending(&self, id: Id) -> bool {
        self.entries.get(&id).is_some_and(|e| e.task.is_some())
    }
    pub fn start(&mut self, bc: bool, handle: &Handle<Image>, image: &mut Image) -> bool {
        let size = image.width();
        if self.budget == 0
            || size <= FLOOR
            || !size.is_power_of_two()
            || size != image.height()
            || !image
                .asset_usage
                .contains(bevy::asset::RenderAssetUsages::MAIN_WORLD)
            || !handle.path().is_some_and(|p| {
                crate::map_art::PALETTE
                    .iter()
                    .any(|(_, file)| p.path() == std::path::Path::new(file))
            })
        {
            return false;
        }
        let ImageSampler::Descriptor(sampler) = &image.sampler else {
            return false;
        };
        let address = (sampler.address_mode_u, sampler.address_mode_v);
        let data = image.data.take().expect("checked RGBA8 source");
        // A small preview is available immediately, even before the first
        // filtered pyramid is ready. Never leave a missing texture on screen.
        let mut preview = Vec::with_capacity(128 * 128 * 4);
        for row in data
            .chunks_exact(size as usize * 4)
            .step_by(size as usize / 128)
        {
            for pixel in row.as_chunks::<4>().0.iter().step_by(size as usize / 128) {
                preview.extend_from_slice(pixel);
            }
        }
        install(
            image,
            128,
            foliage::generate_opaque_mips(&preview, 128, 128).0,
        );
        let task =
            AsyncComputeTaskPool::get().spawn(async move { prepare(bc, data, size, address) });
        self.settled = false;
        self.entries.insert(
            handle.id(),
            Entry {
                size,
                task: Some(task),
                alternate: Vec::new(),
                full: false,
                distance: f32::INFINITY,
            },
        );
        true
    }
}

// Reserve a filtered fallback for every catalog entry before any promotion.
// Keep the sharper level through a small distance change at the cutoff.
fn select(entries: &HashMap<Id, Entry>, budget: usize) -> HashSet<Id> {
    let mut remaining = budget.saturating_sub(entries.len() * bytes(FLOOR));
    let mut candidates: Vec<_> = entries
        .iter()
        .filter(|(_, e)| e.distance.is_finite())
        .collect();
    candidates.sort_by_key(|(id, e)| {
        (
            ((e.distance.sqrt() * if e.full { 0.8 } else { 1. }) * 4.) as u32,
            !e.full,
            **id,
        )
    });
    let mut wanted = HashSet::new();
    for (&id, e) in candidates {
        let cost = bytes(e.size) - bytes(FLOOR);
        if cost <= remaining {
            remaining -= cost;
            wanted.insert(id);
        }
    }
    wanted
}

pub(super) fn update(
    mut stream: ResMut<Stream>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut maps: ResMut<surfaces::SurfaceMaps>,
    camera: Single<(&GlobalTransform, &VisibleEntities), With<Camera3d>>,
    objects: Query<(instances::Surface, &GlobalTransform, &Aabb)>,
) {
    if stream.entries.is_empty() {
        return;
    }
    stream.frames = stream.frames.wrapping_add(1);
    let mut changed = None;
    let count = stream.entries.len();
    stream.entries.retain(|id, _| images.contains(*id));
    maps.derived_maps.retain(|id, _| images.contains(*id));
    if stream.frames % 4 == 1 {
        for e in stream.entries.values_mut() {
            e.distance = f32::INFINITY;
        }
        let (eye, visible) = *camera;
        for entity in visible.iter(TypeId::of::<Mesh3d>()) {
            let Ok((mat, transform, bounds)) = objects.get(*entity) else {
                continue;
            };
            let Some(tex) = materials
                .get(instances::surface(mat))
                .and_then(|m| m.base_color_texture.as_ref())
            else {
                continue;
            };
            let Some(e) = stream.entries.get_mut(&tex.id()) else {
                continue;
            };
            let world = transform.affine();
            let delta = (world.transform_point3a(bounds.center)
                - bevy::math::Vec3A::from(eye.translation()))
            .abs();
            let half = world.matrix3.abs() * bounds.half_extents;
            e.distance = e
                .distance
                .min((delta - half).max(default()).length_squared());
        }
    }
    // Distances only change on survey frames. After all transfers finish
    // there is nothing to rank again until the next survey or catalog edit.
    if stream.settled && count == stream.entries.len() && stream.frames % 4 != 1 {
        return;
    }
    let wanted = select(&stream.entries, stream.budget);
    // Reclaim space before promoting or installing late arrivals. Include all
    // pending floors so a task finishing cannot displace another full texture.
    let evict = stream
        .entries
        .iter()
        .filter(|(id, e)| e.full && !wanted.contains(id))
        .max_by_key(|(_, e)| e.distance as u32)
        .map(|(&id, _)| id);
    if evict.is_none() {
        let mut pending: Vec<_> = stream
            .entries
            .iter_mut()
            .filter(|(_, e)| e.task.is_some())
            .collect();
        pending.sort_by_key(|(_, e)| e.distance as u32);
        for (&id, e) in pending {
            if let Some(data) = block_on(poll_once(e.task.as_mut().unwrap())) {
                e.task = None;
                e.full = wanted.contains(&id);
                {
                    let mut image = images.get_mut(id).unwrap();
                    if e.full {
                        e.alternate = data.base;
                        install(&mut image, e.size, data.full);
                    } else {
                        e.alternate = data.full;
                        install(&mut image, FLOOR, data.base);
                    }
                }
                maps.derived_maps
                    .insert(id, (images.add(data.normal), images.add(data.rough)));
                changed = Some(id);
                break;
            }
        }
    }
    if changed.is_none() {
        let next = evict.or_else(|| {
            stream
                .entries
                .iter()
                .filter(|(id, e)| e.task.is_none() && !e.full && wanted.contains(id))
                .min_by_key(|(_, e)| e.distance as u32)
                .map(|(&id, _)| id)
        });
        if let Some(id) = next {
            let e = stream.entries.get_mut(&id).unwrap();
            let mut image = images.get_mut(id).unwrap();
            if let Some(data) = image.data.take() {
                e.full = !e.full;
                install(
                    &mut image,
                    if e.full { e.size } else { FLOOR },
                    std::mem::replace(&mut e.alternate, data),
                );
                changed = Some(id);
            }
        }
    }
    stream.settled = changed.is_none() && stream.entries.values().all(|e| e.task.is_none());
    if let Some(id) = changed {
        // Rebind existing materials when the GPU image view changes.
        let users: Vec<_> = materials
            .iter()
            .filter(|(_, m)| m.base_color_texture.as_ref().is_some_and(|h| h.id() == id))
            .map(|(key, _)| key)
            .collect();
        for key in users {
            let _ = materials.get_mut(key);
        }
        if stream.trace {
            let total: usize = stream.entries.values().map(|e| bytes(e.size)).sum();
            let resident: usize = stream
                .entries
                .keys()
                .filter_map(|id| images.get(*id)?.data.as_ref().map(Vec::len))
                .sum();
            info!(
                "map texture frame={} full_bytes={total} resident_bytes={resident} edge={} asset={:?}",
                stream.frames,
                images.get(id).unwrap().width(),
                id
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_normals_keep_both_channels_and_the_smallest_mips() {
        let mut normal = surfaces::make_linear_map_image(
            &[124, 132, 255, 255].repeat(64),
            8,
            8,
            ImageAddressMode::Repeat,
            ImageAddressMode::Repeat,
        );
        let mut fallback = normal.clone();
        compact_normal(&mut normal, true);
        let data = normal.data.unwrap();
        assert_eq!(data.len(), (4 + 1 + 1 + 1) * 16);
        assert!(
            data.as_chunks::<16>()
                .0
                .iter()
                .all(|b| b[0] == 124 && b[8] == 132)
        );
        compact_normal(&mut fallback, false);
        assert_eq!(fallback.data.unwrap(), [124, 132].repeat(64 + 16 + 4 + 1));
    }

    #[test]
    fn visibility_and_distance_share_the_budget_with_pending_fallbacks() {
        let images = Assets::<Image>::default();
        let a = images.reserve_handle();
        let b = images.reserve_handle();
        let c = images.reserve_handle();
        let entry = |distance, full| Entry {
            size: 1024,
            task: None,
            alternate: vec![],
            full,
            distance,
        };
        let mut entries = HashMap::from([
            (a.id(), entry(100., true)),
            (b.id(), entry(81., false)),
            (c.id(), entry(f32::INFINITY, false)),
        ]);
        let limit = bytes(1024) + 2 * bytes(FLOOR);
        assert!(select(&entries, limit - 1).is_empty());
        // A small camera movement should not swap two similar surfaces.
        assert_eq!(select(&entries, limit), HashSet::from([a.id()]));
        entries.get_mut(&b.id()).unwrap().distance = 4.;
        assert_eq!(select(&entries, limit), HashSet::from([b.id()]));
        assert_eq!(
            select(&entries, usize::MAX),
            HashSet::from([a.id(), b.id()])
        );
    }

    #[test]
    fn fallback_starts_at_a_complete_mip_and_ends_at_one_texel() {
        let pixels = vec![127; 1024 * 1024 * 4];
        let (chain, _) = foliage::generate_opaque_mips(&pixels, 1024, 1024);
        assert_eq!(chain.len(), bytes(1024));
        let mut image = Image::default();
        install(&mut image, FLOOR, chain[pixels.len()..].to_vec());
        assert_eq!(image.data.unwrap().len(), bytes(FLOOR));
        assert_eq!(image.texture_descriptor.mip_level_count, 10);
    }
}
