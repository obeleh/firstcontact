//! Simplified meshes for heavy models that cover few pixels.
//!
//! Each mesh with at least [`MIN_TRIANGLES`] triangles gets up to three
//! reduced index buffers. A level is chosen only while the model is small
//! enough on screen that its geometric error stays under about one pixel,
//! so the switch is not visible. The sun's cascades draw the same level, so
//! distant shadows get cheaper too. Results are cached per mesh asset and
//! built on the async compute pool.
use bevy::asset::RenderAssetUsages;
use bevy::camera::primitives::Aabb;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues, morph::MeshMorphWeights};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use std::collections::HashMap;

const MIN_TRIANGLES: usize = 1500;
/// Screen heights in pixels below which each level is used.
/// Large models close by keep most of their detail, so even the finest
/// level removes many triangles from buildings that fill the screen.
const LEVEL_PIXELS: [f32; LEVELS] = [1536., 384., 96.];
const LEVELS: usize = 3;
/// Maximum error, in pixels, at the switch height.
const ERROR_PIXELS: f32 = 1.;
/// A level is kept only if it removes at least this share of triangles.
const MIN_SAVING: f32 = 0.3;

type Levels = [Option<Handle<Mesh>>; LEVELS];
type Reduced = [Option<Vec<u32>>; LEVELS];

#[derive(Resource, Default)]
pub(super) struct LodCache {
    done: HashMap<AssetId<Mesh>, Levels>,
    pending: HashMap<AssetId<Mesh>, Task<Reduced>>,
    waiting: std::collections::HashSet<AssetId<Mesh>>,
}

#[derive(Component)]
pub(super) struct AutoLod {
    base: Handle<Mesh>,
    level: usize,
}

#[cfg(feature = "fps-profile")]
impl AutoLod {
    /// The full-detail mesh this entity was loaded with.
    pub(super) fn base(&self) -> &Handle<Mesh> {
        &self.base
    }
}

pub(super) fn enabled() -> bool {
    std::env::var("FC_AUTO_LOD").map_or(true, |v| v != "0")
}

fn simplify(positions: Vec<[f32; 3]>, indices: Vec<u32>) -> Reduced {
    let mut last = indices.len();
    LEVEL_PIXELS.map(|pixels| {
        let mut reduced = vec![0; indices.len()];
        let count = meshoptimizer::simplify(
            &mut reduced,
            &indices,
            indices.len(),
            positions.as_flattened(),
            positions.len(),
            size_of::<[f32; 3]>(),
            indices.len() / 100 * 3,
            ERROR_PIXELS / pixels,
            0,
            None,
        )
        .unwrap_or(0);
        reduced.truncate(count);
        if (reduced.len() as f32) > (1. - MIN_SAVING) * last as f32 || reduced.is_empty() {
            return None;
        }
        last = reduced.len();
        Some(reduced)
    })
}

fn source(mesh: &Mesh) -> Option<(Vec<[f32; 3]>, Vec<u32>)> {
    // GPU-only meshes lose their data before the levels are ready.
    // Reducing a morphing face by position alone also pulls the lid
    // across the iris and smears the brow when the soldier blinks.
    if !mesh.asset_usage.contains(RenderAssetUsages::MAIN_WORLD)
        || mesh.primitive_topology() != PrimitiveTopology::TriangleList
        || matches!(mesh.try_has_morph_targets(), Ok(true))
    {
        return None;
    }
    let Ok(Some(VertexAttributeValues::Float32x3(positions))) =
        mesh.try_attribute_option(Mesh::ATTRIBUTE_POSITION)
    else {
        return None;
    };
    let indices: Vec<u32> = match mesh.try_indices_option() {
        Ok(Some(Indices::U32(i))) => i.clone(),
        Ok(Some(Indices::U16(i))) => i.iter().map(|&i| u32::from(i)).collect(),
        _ => return None,
    };
    (indices.len() / 3 >= MIN_TRIANGLES).then(|| (positions.clone(), indices))
}

/// Starts simplification for newly seen meshes and collects finished ones.
#[allow(clippy::type_complexity)]
pub(super) fn build(
    mut commands: Commands,
    mut cache: ResMut<LodCache>,
    mut meshes: ResMut<Assets<Mesh>>,
    changed: Query<
        (Entity, &Mesh3d),
        (
            Changed<Mesh3d>,
            Without<AutoLod>,
            Without<super::scene::MeshDetail>,
            Without<MeshMorphWeights>,
        ),
    >,
    all: Query<
        (Entity, &Mesh3d),
        (
            Without<AutoLod>,
            Without<super::scene::MeshDetail>,
            Without<MeshMorphWeights>,
        ),
    >,
) {
    let pool = AsyncComputeTaskPool::get();
    let cache = &mut *cache;
    let mut seen: Vec<AssetId<Mesh>> = changed.iter().map(|(_, m)| m.id()).collect();
    seen.extend(cache.waiting.drain());
    for id in seen {
        if cache.done.contains_key(&id) || cache.pending.contains_key(&id) {
            continue;
        }
        let Some(mesh) = meshes.get(id) else {
            cache.waiting.insert(id);
            continue;
        };
        match source(mesh) {
            Some((positions, indices)) => {
                cache
                    .pending
                    .insert(id, pool.spawn(async move { simplify(positions, indices) }));
            }
            None => {
                cache.done.insert(id, Default::default());
            }
        }
    }
    let ready: Vec<_> = cache
        .pending
        .iter_mut()
        .filter_map(|(id, task)| check_ready(task).map(|r| (*id, r)))
        .collect();
    let rescan = !ready.is_empty();
    for (id, result) in ready {
        cache.pending.remove(&id);
        let levels = match meshes.get(id).cloned() {
            Some(base) => result.map(|indices| {
                indices.map(|indices| {
                    let mut mesh = base.clone();
                    mesh.insert_indices(Indices::U32(indices));
                    meshes.add(mesh)
                })
            }),
            None => Default::default(),
        };
        cache.done.insert(id, levels);
    }
    let mut tag = |entity: Entity, mesh: &Mesh3d| {
        if cache
            .done
            .get(&mesh.id())
            .is_some_and(|l| l.iter().any(Option::is_some))
        {
            commands.entity(entity).insert(AutoLod {
                base: mesh.0.clone(),
                level: 0,
            });
        }
    };
    if rescan {
        for (entity, mesh) in &all {
            tag(entity, mesh);
        }
    } else {
        for (entity, mesh) in &changed {
            tag(entity, mesh);
        }
    }
}

/// Picks each heavy model's level from its height on screen.
#[allow(clippy::type_complexity)]
pub(super) fn select(
    mut commands: Commands,
    cache: Res<LodCache>,
    camera: Single<(&GlobalTransform, &Projection, &Camera), With<Camera3d>>,
    mut parts: Query<
        (
            Entity,
            &mut Mesh3d,
            &Aabb,
            &GlobalTransform,
            &mut AutoLod,
            Has<MeshMorphWeights>,
        ),
        Without<super::scene::MeshDetail>,
    >,
) {
    let (eye, projection, camera) = *camera;
    let Projection::Perspective(lens) = projection else {
        return;
    };
    let height = camera
        .physical_viewport_size()
        .map_or(1440., |s| s.y as f32);
    let pixels_per_radian = height / lens.fov;
    let eye = eye.translation();
    for (entity, mut mesh, aabb, xf, lod, morphs) in &mut parts {
        let mut lod = lod;
        // Morph targets added after loading, such as the boots' toe bend,
        // live on the base mesh only: a reduced copy made before them would
        // draw the part unbent.
        if morphs {
            if mesh.0 != lod.base {
                mesh.0 = lod.base.clone();
            }
            commands.entity(entity).remove::<AutoLod>();
            continue;
        }
        let Some(levels) = cache.done.get(&lod.base.id()) else {
            continue;
        };
        // Another system replaced the mesh, such as a garment or an edit.
        let current = if lod.level == 0 {
            Some(&lod.base)
        } else {
            levels[lod.level - 1].as_ref()
        };
        if current != Some(&mesh.0) {
            commands.entity(entity).remove::<AutoLod>();
            continue;
        }
        let (scale, _, _) = xf.to_scale_rotation_translation();
        let diameter = 2. * (Vec3::from(aabb.half_extents) * scale.abs()).length();
        let distance = xf
            .transform_point(Vec3::from(aabb.center))
            .distance(eye)
            .max(0.01);
        let pixels = diameter / distance * pixels_per_radian;
        // Return to more detail only 15% past each threshold.
        let wanted = LEVEL_PIXELS
            .into_iter()
            .enumerate()
            .filter(|&(i, _)| levels[i].is_some())
            .filter(|&(i, limit)| pixels < limit * if lod.level > i { 1.15 } else { 1. })
            .map(|(i, _)| i + 1)
            .next_back()
            .unwrap_or(0);
        if wanted != lod.level {
            lod.level = wanted;
            mesh.0 = if wanted == 0 {
                lod.base.clone()
            } else {
                levels[wanted - 1].clone().unwrap()
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(cells: u32, mut height: impl FnMut(f32, f32) -> f32) -> (Vec<[f32; 3]>, Vec<u32>) {
        let side = cells + 1;
        let positions = (0..side * side)
            .map(|i| {
                let (x, z) = (
                    (i % side) as f32 / cells as f32,
                    (i / side) as f32 / cells as f32,
                );
                [x, height(x, z), z]
            })
            .collect();
        let indices = (0..cells * cells)
            .flat_map(|c| {
                let i = c % cells + c / cells * side;
                [i, i + side, i + 1, i + 1, i + side, i + side + 1]
            })
            .collect();
        (positions, indices)
    }

    #[test]
    fn a_smooth_mesh_gets_smaller_levels_that_reuse_its_vertices() {
        let (positions, indices) = grid(60, |x, z| 0.05 * (x * 25.).sin() * (z * 20.).cos());
        let count = positions.len() as u32;
        let levels = simplify(positions, indices.clone());
        let kept: Vec<Vec<u32>> = levels.into_iter().flatten().collect();
        assert!(kept.len() >= 2, "{} levels", kept.len());
        let mut last = indices.len();
        for level in &kept {
            assert!(level.len() as f32 <= (1. - MIN_SAVING) * last as f32);
            assert!(level.iter().all(|&i| i < count));
            last = level.len();
        }
    }

    #[test]
    fn a_mesh_that_cannot_lose_detail_unseen_keeps_its_own() {
        // Random spikes: every vertex matters at one pixel of error.
        let mut seed = 7u32;
        let (positions, indices) = grid(40, |_, _| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as f32 / 65_536.
        });
        assert!(simplify(positions, indices).iter().all(Option::is_none));
    }

    #[test]
    fn only_heavy_indexed_triangle_meshes_are_simplified() {
        let heavy = Sphere::new(1.).mesh().ico(20).unwrap();
        assert!(source(&heavy).is_some());
        let light = Mesh::from(Cuboid::default());
        assert!(source(&light).is_none());
    }

    #[test]
    fn a_face_that_blinks_keeps_every_triangle() {
        let face = Sphere::new(1.).mesh().ico(20).unwrap();
        let shapes = vec![bevy::mesh::morph::MorphAttributes::default(); face.count_vertices()];
        assert!(source(&face.with_morph_targets(shapes)).is_none());
    }

    #[test]
    fn a_part_given_morph_targets_after_loading_goes_back_to_its_full_mesh() {
        // The boots get their toe bend once their scene is ready, after the
        // reduced copies may already have been made without it.
        let mut app = App::new();
        app.insert_resource(LodCache::default())
            .add_systems(Update, select);
        let base = Handle::<Mesh>::Uuid(bevy::asset::uuid::Uuid::from_u128(1), default());
        let reduced = Handle::<Mesh>::Uuid(bevy::asset::uuid::Uuid::from_u128(2), default());
        app.world_mut()
            .resource_mut::<LodCache>()
            .done
            .insert(base.id(), [Some(reduced.clone()), None, None]);
        app.world_mut().spawn((
            Camera3d::default(),
            Projection::Perspective(PerspectiveProjection::default()),
            Camera::default(),
            GlobalTransform::default(),
        ));
        let part = || {
            (
                Mesh3d(reduced.clone()),
                Aabb::from_min_max(Vec3::splat(-0.1), Vec3::splat(0.1)),
                GlobalTransform::from_translation(Vec3::Z * -40.),
                AutoLod {
                    base: base.clone(),
                    level: 1,
                },
            )
        };
        let boot = app
            .world_mut()
            .spawn((part(), MeshMorphWeights::Reference(Entity::PLACEHOLDER)))
            .id();
        let plain = app.world_mut().spawn(part()).id();
        app.update();
        let world = app.world();
        assert_eq!(world.get::<Mesh3d>(boot).unwrap().0, base);
        assert!(world.get::<AutoLod>(boot).is_none());
        assert_eq!(world.get::<Mesh3d>(plain).unwrap().0, reduced);
    }

    /// Scenery tiles exist only on the GPU after their first frame. The
    /// background task used to finish later and copy a mesh that was gone,
    /// which ended the game on Temple.
    #[test]
    fn a_mesh_that_moves_to_the_gpu_is_left_alone() {
        for (usage, simplified) in [
            (RenderAssetUsages::RENDER_WORLD, false),
            (RenderAssetUsages::default(), true),
        ] {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, AssetPlugin::default()))
                .init_asset::<Mesh>()
                .init_resource::<LodCache>()
                .add_systems(Update, build);
            let mut mesh = Sphere::new(1.).mesh().ico(20).unwrap();
            mesh.asset_usage = usage;
            let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
            let entity = app.world_mut().spawn(Mesh3d(mesh.clone())).id();
            app.update();
            if usage == RenderAssetUsages::RENDER_WORLD {
                let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
                meshes.get_mut(&mesh).unwrap().take_gpu_data().unwrap();
            }
            for _ in 0..500 {
                if app
                    .world()
                    .resource::<LodCache>()
                    .done
                    .contains_key(&mesh.id())
                {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
                app.update();
            }
            app.update();
            assert!(
                app.world()
                    .resource::<LodCache>()
                    .done
                    .contains_key(&mesh.id())
            );
            assert_eq!(app.world().get::<AutoLod>(entity).is_some(), simplified);
        }
    }
}
