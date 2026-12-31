//! Cull directional shadows against their receiving camera slices on every map.
//! Embassy also caches static scenery visibility by eye cell and sun direction.
use bevy::camera::{
    primitives::{Aabb, Frustum},
    visibility::NoFrustumCulling,
};
use bevy::ecs::system::EntityCommands;
use bevy::shape::{HalfSpace, ViewFrustum};
use bevy::{camera::CameraProjection, math::Vec3A};
use bevy::{camera::visibility::VisibleEntities, prelude::*};
use std::{
    any::TypeId,
    collections::{HashMap, VecDeque},
};

#[derive(Clone, Copy)]
struct Bounds {
    lo: Vec3,
    hi: Vec3,
}

#[derive(Clone)]
struct Wall {
    axis: usize,
    plane: f32,
    lo: Vec2,
    hi: Vec2,
}

impl Wall {
    fn new(s: &crate::sim::Solid) -> Option<Self> {
        if s.collision_only
            || !matches!(s.name, "brick" | "stone" | "concrete" | "facade")
            || s.pose.rotation != Quat::IDENTITY
            || s.size.y < 2.4
            || s.size.x.max(s.size.z) < 3.
            || s.size.x.min(s.size.z) < 0.1
        {
            return None;
        }
        let axis = if s.size.x < s.size.z { 0 } else { 2 };
        let c = s.pose.translation;
        let center = vec2(c[2 - axis], c.y);
        let half = vec2(s.size[2 - axis], s.size.y) * 0.5;
        Some(Self {
            axis,
            plane: c[axis],
            lo: center - half,
            hi: center + half,
        })
    }

    // A portal has jambs, a lintel and sometimes a sill. Extend each
    // opaque strip through touching coplanar panels, stopping at openings.
    // Inset bounds by 4 cm only after checking for an actual shared edge.
    fn joined(&self, other: &Self, along: usize) -> Option<Self> {
        if self.axis != other.axis || self.plane != other.plane {
            return None;
        }
        let across = 1 - along;
        let mut lo = self.lo.max(other.lo);
        let mut hi = self.hi.min(other.hi);
        if lo[along] > hi[along] || hi[across] <= lo[across] {
            return None;
        }
        lo[along] = self.lo[along].min(other.lo[along]);
        hi[along] = self.hi[along].max(other.hi[along]);
        if (lo.cmpge(self.lo).all() && hi.cmple(self.hi).all())
            || (lo.cmpge(other.lo).all() && hi.cmple(other.hi).all())
        {
            return None;
        }
        Some(Self {
            axis: self.axis,
            plane: self.plane,
            lo,
            hi,
        })
    }

    // A detail in the umbra of an opaque wall cannot add any shadow
    // downstream. Test the entire source box, including sway allowance.
    fn shades(&self, target: Bounds, sun: Vec3) -> bool {
        let a = self.axis;
        if sun[a].abs() < 0.001 {
            return false;
        }
        let project = |p: Vec3| vec2(p[2 - a], p.y);
        [target.lo[a], target.hi[a]].into_iter().all(|edge| {
            let t = (self.plane - edge) / sun[a];
            let offset = project(sun) * t;
            t > 0.25
                && (project(target.lo) + offset)
                    .cmpge(self.lo + Vec2::splat(0.12))
                    .all()
                && (project(target.hi) + offset)
                    .cmple(self.hi - Vec2::splat(0.12))
                    .all()
        })
    }

    fn hides(&self, eye: Bounds, target: Bounds) -> bool {
        let a = self.axis;
        // Order the two boxes along the wall normal. Neither may straddle
        // the plane. Leave room between the eye and the near clip plane.
        let (left, right) = if eye.hi[a] < self.plane - 0.25 && target.lo[a] > self.plane {
            (eye, target)
        } else if eye.lo[a] > self.plane + 0.25 && target.hi[a] < self.plane {
            (target, eye)
        } else {
            return false;
        };
        // Every possible segment crosses at an interpolation fraction in
        // [t0,t1]. Both extreme cross-sections must fit inside ONE wall.
        let t0 = (self.plane - left.hi[a]) / (right.hi[a] - left.hi[a]);
        let t1 = (self.plane - left.lo[a]) / (right.lo[a] - left.lo[a]);
        let project = |p: Vec3| vec2(p[2 - a], p.y);
        [t0, t1].into_iter().all(|t| {
            project(left.lo)
                .lerp(project(right.lo), t)
                .cmpge(self.lo + Vec2::splat(0.04))
                .all()
                && project(left.hi)
                    .lerp(project(right.hi), t)
                    .cmple(self.hi - Vec2::splat(0.04))
                    .all()
        })
    }
}

/// Imported buildings span many cells and their roots need not be near the
/// visible geometry. Test each renderable part, using its current world box.
#[derive(Component, Default)]
pub(super) enum ModelVisibility {
    #[default]
    Unchecked,
    Visible(Vec3),
    Behind(usize),
}

impl ModelVisibility {
    fn hidden(&mut self, walls: &[Wall], eye: Vec3, local: &Aabb, pose: &GlobalTransform) -> bool {
        // A stale visible result only costs an extra draw. A stale hidden
        // result would cause pop-in, so recheck that wall on every frame,
        // including after a wall edit, a change of mesh tier or wind sway.
        if let Self::Visible(from) = *self
            && from.distance_squared(eye) < 1.
        {
            return false;
        }
        let world = world_bounds(local, pose);
        // The hedge shader bends tips by 1% of their height after culling.
        let pad = Vec3::splat(0.08);
        let target = Bounds {
            lo: Vec3::from(world.center - world.half_extents) - pad,
            hi: Vec3::from(world.center + world.half_extents) + pad,
        };
        let viewer = Bounds { lo: eye, hi: eye };
        if let Self::Behind(i) = *self
            && walls.get(i).is_some_and(|wall| wall.hides(viewer, target))
        {
            return true;
        }
        if let Some(i) = walls.iter().position(|wall| wall.hides(viewer, target)) {
            *self = Self::Behind(i);
            true
        } else {
            *self = Self::Visible(eye);
            false
        }
    }
}

#[derive(Component)]
pub(super) struct Group {
    index: usize,
    center: Vec3,
    diameter: f32,
}

#[derive(Component, Default, Clone)]
pub(super) struct Cells {
    walls: Vec<Wall>,
    groups: Vec<Bounds>,
    rooms: Vec<(Bounds, [usize; 4])>,
    interior: Vec<Option<usize>>,
    indices: HashMap<IVec3, usize>,
    masks: HashMap<IVec3, Vec<Option<bool>>>,
    order: VecDeque<IVec3>,
    shadow: Option<(Vec3, Vec<bool>)>,
}

impl Cells {
    pub fn new(solids: &[crate::sim::Solid]) -> Self {
        let mut walls: Vec<_> = solids.iter().filter_map(Wall::new).take(192).collect();
        let n = walls.len();
        'pairs: for i in 0..n {
            for j in i + 1..n {
                for axis in 0..2 {
                    if let Some(strip) = walls[i].joined(&walls[j], axis) {
                        walls.push(strip);
                        if walls.len() >= 256 {
                            break 'pairs;
                        }
                    }
                }
            }
        }
        Self { walls, ..default() }
    }

    pub fn refresh_walls(&mut self, solids: &[crate::sim::Solid]) {
        let mut next = Self::new(solids);
        next.groups = std::mem::take(&mut self.groups);
        next.indices = std::mem::take(&mut self.indices);
        *self = next;
    }

    pub fn add(&mut self, entity: &mut EntityCommands, center: Vec3, radius: f32) {
        if radius > 3. {
            return;
        }
        let key = (center / 2.).floor().as_ivec3();
        let index = *self.indices.entry(key).or_insert_with(|| {
            self.groups.push(Bounds {
                lo: center,
                hi: center,
            });
            self.groups.len() - 1
        });
        let group = &mut self.groups[index];
        group.lo = group.lo.min(center - Vec3::splat(radius));
        group.hi = group.hi.max(center + Vec3::splat(radius));
        entity.insert(Group {
            index,
            center,
            diameter: 2. * radius,
        });
    }

    // Bin static details by the nearest opaque panels in the four cardinal
    // directions. These are candidates, never a claim that a room is sealed.
    pub fn index_rooms(&mut self) {
        let mut bins = HashMap::new();
        self.interior.resize(self.groups.len(), None);
        for (index, group) in self.groups.iter().enumerate() {
            let center = (group.lo + group.hi) * 0.5;
            let mut panels = [usize::MAX; 4];
            let mut distance = [f32::INFINITY; 4];
            for (i, wall) in self.walls.iter().enumerate() {
                let p = vec2(center[2 - wall.axis], center.y);
                if p.cmplt(wall.lo).any() || p.cmpgt(wall.hi).any() {
                    continue;
                }
                let d = wall.plane - center[wall.axis];
                let side = wall.axis + usize::from(d > 0.);
                if d.abs() < distance[side] {
                    panels[side] = i;
                    distance[side] = d.abs();
                }
            }
            if panels.contains(&usize::MAX) {
                continue;
            }
            let room = *bins.entry(panels).or_insert_with(|| {
                self.rooms.push((*group, panels));
                self.rooms.len() - 1
            });
            let bounds = &mut self.rooms[room].0;
            bounds.lo = bounds.lo.min(group.lo);
            bounds.hi = bounds.hi.max(group.hi);
            self.interior[index] = Some(room);
        }
    }

    // A tall wall can hide a tree's trunk while the wind moves its crown
    // above the roof. Treat that as a shadow LOD, never as a visibility
    // test for the tree itself. Leave room to peek around a jamb before
    // the trunk appears, and don't change the decision as the eye turns.
    fn hides_trunk(&self, eye: Vec3, root: Vec3) -> bool {
        let viewer = Bounds {
            lo: eye - Vec3::splat(0.25),
            hi: eye + Vec3::splat(0.25),
        };
        let trunk = Bounds {
            lo: root - vec3(1., 0., 1.),
            hi: root + vec3(1., 6., 1.),
        };
        self.walls
            .iter()
            .any(|wall| wall.hi.y - wall.lo.y >= 4. && wall.hides(viewer, trunk))
    }

    fn shadow_mask(&mut self, sun: Vec3) -> &[bool] {
        if self.shadow.as_ref().is_none_or(|(dir, _)| *dir != sun) {
            self.shadow = Some((
                sun,
                self.groups
                    .iter()
                    .map(|&g| self.walls.iter().any(|w| w.shades(g, sun)))
                    .collect(),
            ));
        }
        &self.shadow.as_ref().unwrap().1
    }

    // The frustum usually contains only part of the map. Project a group
    // against walls once, the first time it enters this cell's view.
    fn mask(&mut self, eye: Vec3) -> impl FnMut(usize) -> bool + '_ {
        const CAPACITY: usize = 128;
        let size = vec3(2., 0.5, 2.);
        let key = (eye / size).floor().as_ivec3();
        let lo = key.as_vec3() * size;
        let cell = Bounds { lo, hi: lo + size };
        let mut recycled = None;
        if self.order.len() == CAPACITY
            && !self.masks.contains_key(&key)
            && let Some(old) = self.order.pop_front()
        {
            // Evict just the oldest cell, keeping the return path warm.
            recycled = self.masks.remove(&old);
        }
        let groups = &self.groups;
        let rooms = &self.rooms;
        let interior = &self.interior;
        let walls = &self.walls;
        let hidden = self.masks.entry(key).or_insert_with(|| {
            self.order.push_back(key);
            if let Some(mut mask) = recycled {
                mask.fill(None);
                mask
            } else {
                vec![None; groups.len() + rooms.len()]
            }
        });
        move |index: usize| {
            if let Some(result) = hidden[index] {
                return result;
            }
            // Only reject the entire room if one solid panel covers every
            // ray to its contents. A doorway or window forces finer tests.
            if let Some(&Some(room)) = interior.get(index) {
                let (bounds, panels) = &rooms[room];
                if *hidden[groups.len() + room]
                    .get_or_insert_with(|| panels.iter().any(|&i| walls[i].hides(cell, *bounds)))
                {
                    hidden[index] = Some(true);
                    return true;
                }
            }
            *hidden[index].get_or_insert_with(|| {
                let group = groups[index];
                walls.iter().any(|wall| wall.hides(cell, group))
            })
        }
    }
}

pub(super) fn cull(
    mut maps: Query<&mut Cells>,
    mut camera: Single<
        (&GlobalTransform, &mut VisibleEntities, &Camera, &Projection),
        With<Camera3d>,
    >,
    groups: Query<&Group>,
    mut parts: Query<(&Aabb, &GlobalTransform, &mut ModelVisibility), Without<NoFrustumCulling>>,
) {
    let Ok(mut cells) = maps.single_mut() else {
        return;
    };
    let eye = camera.0.translation();
    camera.1.get_mut(TypeId::of::<Mesh3d>()).retain(|&e| {
        !parts
            .get_mut(e)
            .is_ok_and(|(bounds, pose, mut part)| part.hidden(&cells.walls, eye, bounds, pose))
    });
    let mut hidden = cells.mask(eye);
    // Only trim subpixel decorations. View depth (rather than Euclidean
    // distance) protects off-centre silhouettes and zoomed-in views.
    let forward = *camera.0.forward();
    let slope = match (camera.2.physical_viewport_size(), camera.3) {
        (Some(size), Projection::Perspective(p)) if size.y > 0 => {
            (p.fov * 0.5).tan() / size.y as f32
        }
        _ => 0.,
    };
    camera.1.get_mut(TypeId::of::<Mesh3d>()).retain(|&e| {
        !groups
            .get(e)
            .is_ok_and(|g| hidden(g.index) || g.diameter < slope * (g.center - eye).dot(forward))
    });
}

type CullablePlant = (With<super::scene::TerrainPlant>, Without<NoFrustumCulling>);

/// Only trim the camera list. A plant behind a hill can still cast a visible
/// shadow, and the simulation must keep all cover and collision data.
pub(super) fn cull_ground_plants(
    map: Res<crate::sim::Range>,
    mut camera: Single<(&GlobalTransform, &mut VisibleEntities), With<Camera3d>>,
    plants: Query<(&Aabb, &GlobalTransform), CullablePlant>,
) {
    let Some(terrain) = &map.5.terrain else {
        return;
    };
    let eye = camera.0.translation();
    camera.1.get_mut(TypeId::of::<Mesh3d>()).retain(|&entity| {
        !plants
            .get(entity)
            .is_ok_and(|(bounds, pose)| terrain_hides(terrain, eye, world_bounds(bounds, pose)))
    });
}

/// Test up to twelve cross sections of the opaque terrain mesh between the
/// eye and the near face of a plant. A single row must hide the whole box.
/// Grid edges are linear, so checking every vertex bracketing the projected
/// interval also covers the spaces between them. Skipping rows is conservative.
fn terrain_hides(terrain: &crate::sim::maps::TerrainMesh, eye: Vec3, target: Aabb) -> bool {
    let offset = Vec3::from(target.center) - eye;
    let extent = Vec3::from(target.half_extents) + Vec3::splat(SWAY_MARGIN);
    let cell = terrain.cell_size;
    let grid = (eye.xz() - Vec2::from_array(terrain.origin)) / cell;
    let (depth, side, lines, width, start, across) = if offset.z.abs() > offset.x.abs() {
        (2, 0, terrain.rows, terrain.cols, grid.y, grid.x)
    } else {
        (0, 2, terrain.cols, terrain.rows, grid.x, grid.y)
    };
    let near = offset[depth].abs() - extent[depth];
    if near < 5. || extent[side] > 4. {
        return false;
    }

    // On either side of the eye the silhouette can be on the near or far
    // face. Use the outermost slopes through all eight corners.
    let far = offset[depth].abs() + extent[depth];
    let left = offset[side] - extent[side];
    let right = offset[side] + extent[side];
    let top = offset.y + extent.y;
    let left = left / if left < 0. { near } else { far };
    let right = right / if right < 0. { far } else { near };
    let top = top / if top < 0. { far } else { near };
    let step = offset[depth].signum() * (near / (cell * 12.)).max(1.);
    for i in 1..=12 {
        let line = (start + step * i as f32).round();
        let distance = (line - start).abs();
        let metres = distance * cell;
        if line < 0. || line >= lines as f32 || metres > near - 0.1 || metres < 0.5 {
            continue;
        }
        let first = (across + distance * left).floor();
        let last = (across + distance * right).ceil();
        if first < 0. || last >= width as f32 {
            continue;
        }
        let limit = eye.y + metres * top + 0.05;
        let line = line as usize;
        if (first as usize..=last as usize).all(|j| {
            let (x, z) = if depth == 2 { (j, line) } else { (line, j) };
            terrain.heights[z * terrain.cols + x] > limit
        }) {
            return true;
        }
    }
    false
}

fn minimum_projection(corners: &[Vec3A; 8], normal: Vec3A) -> f32 {
    corners
        .iter()
        .map(|&p| normal.dot(p))
        .fold(f32::INFINITY, f32::min)
}

// Both tests must cover leaf movement, jitter, normal bias and filtering.
const SWAY_MARGIN: f32 = 0.3;

fn caster_padding(texel_size: f32) -> f32 {
    SWAY_MARGIN + texel_size * 12.
}

// Only the portion of a sun cascade sampled by the camera needs casters.
// Move its side planes inwards along their existing normals. They stay
// parallel to sun rays, so off-screen objects can still cast into view.
// Never move the near plane or change the light's actual projection.
fn fit_receivers(frustum: &mut Frustum, corners: [Vec3A; 8], padding: f32) {
    for plane in &mut frustum.half_spaces[..ViewFrustum::NEAR_PLANE_IDX] {
        let normal = plane.normal();
        let limit = minimum_projection(&corners, normal);
        let d = padding - limit;
        if d < plane.d() {
            *plane = HalfSpace::new(Vec3::from(normal).extend(d));
        }
    }
}

pub(super) fn fit_shadows(
    mut lights: Query<(
        &bevy::light::CascadeShadowConfig,
        &bevy::light::Cascades,
        &mut bevy::camera::primitives::CascadesFrusta,
        Has<bevy::light::FixedFarCascade>,
    )>,
    cameras: Query<(&GlobalTransform, &Projection), With<Camera3d>>,
    hud: Query<(), (With<Camera2d>, Without<Camera3d>)>,
) {
    for (config, cascades, mut frusta, fixed_far) in &mut lights {
        // Bevy builds cascades for all cameras, but prepares lights only
        // for 3D views. Avoid testing every 3D caster again for the HUD.
        frusta.frusta.retain(|camera, _| !hud.contains(*camera));
        for (camera, views) in &mut frusta.frusta {
            let (Some(levels), Ok((eye, Projection::Perspective(lens)))) =
                (cascades.cascades.get(camera), cameras.get(*camera))
            else {
                continue;
            };
            let mut near: f32 = 0.;
            let fitted = views.len() - usize::from(fixed_far);
            for ((view, level), &far) in views
                .iter_mut()
                .zip(levels)
                .zip(&config.bounds)
                .take(fitted)
            {
                let corners = lens
                    .get_frustum_corners(-near, -far)
                    .map(|p| eye.affine().transform_point3a(p));
                // Both adjacent cascades contribute in the blend region.
                near = far * (1. - config.overlap_proportion);
                fit_receivers(view, corners, caster_padding(level.texel_size));
            }
        }
    }
}

// A caster can reach the camera slice only along a ray from a
// receiver toward the sun. For each test direction the minimum over
// the eight corners bounds every receiver, including cascade overlap.
fn add_caster_planes(
    planes: &mut Vec<HalfSpace>,
    corners: [Vec3A; 8],
    sun: Vec3A,
    camera: &Frustum,
    padding: f32,
) {
    let mut support = |normal: Vec3A| {
        let limit = minimum_projection(&corners, normal);
        // Point outward so a box fully inside this half-space can be dropped.
        planes.push(HalfSpace::new(Vec3::from(-normal).extend(limit - padding)));
    };
    for face in &camera.half_spaces {
        let normal = face.normal();
        if normal.dot(sun) > 0. {
            support(normal);
        }
    }
    // Project the slice along the sun rays. Each silhouette edge is
    // horizontal, vertical or one of the four near-to-far edges.
    for (a, b) in [(4, 5), (5, 6), (0, 4), (1, 5), (2, 6), (3, 7)] {
        if let Some(axis) = sun.cross(corners[b] - corners[a]).try_normalize() {
            support(axis);
            support(-axis);
        }
    }
}

// Every receiver satisfies n·p >= limit for each inward camera face,
// and p.y >= bottom. Add a nonnegative multiple of the latter to the
// former so the new normal is perpendicular to the sun. The resulting
// plane retains all points on every ray from a receiver to the sun.
fn add_floor_planes(
    planes: &mut Vec<HalfSpace>,
    corners: &[Vec3A; 8],
    sun: Vec3A,
    camera: &Frustum,
    padding: f32,
    bottom: f32,
) {
    if sun.y < 0.01 {
        return;
    }
    for face in &camera.half_spaces {
        let n = face.normal();
        let k = -n.dot(sun) / sun.y;
        if k <= 0. {
            continue;
        }
        let axis = n + Vec3A::Y * k;
        let length = axis.length();
        if length > 0.001 {
            let limit = minimum_projection(corners, n) + k * bottom;
            planes.push(HalfSpace::new(
                Vec3::from(-axis).extend(limit - padding * length),
            ));
        }
    }
}

fn world_bounds(local: &Aabb, transform: &GlobalTransform) -> Aabb {
    let affine = transform.affine();
    Aabb {
        center: affine.transform_point3a(local.center),
        half_extents: affine.matrix3.abs() * local.half_extents.abs(),
    }
}

fn misses_receivers(planes: &[HalfSpace], local: &Aabb, transform: &GlobalTransform) -> bool {
    let world = world_bounds(local, transform);
    planes
        .iter()
        .any(|plane| world.is_in_half_space_identity(plane))
}

fn receiver_floor(
    visible: &VisibleEntities,
    bounds: &Query<(&Aabb, &GlobalTransform), Without<NoFrustumCulling>>,
    non_receivers: &Query<(), With<bevy::light::NotShadowReceiver>>,
) -> Option<f32> {
    let mut low = f32::INFINITY;
    for &entity in visible.iter(TypeId::of::<Mesh3d>()) {
        // Missing or opted-out bounds make the height limit unreliable.
        let (aabb, transform) = bounds.get(entity).ok()?;
        let y = world_bounds(aabb, transform).min().y;
        if !y.is_finite() {
            return None;
        }
        // Only look up the marker for a new minimum, such as the sky dome.
        if y < low && !non_receivers.contains(entity) {
            low = y;
        }
    }
    low.is_finite().then_some(low)
}

/// Fog volumes other than the world haze: smoke and blast clouds.
type SmokeFog = (
    With<bevy::light::FogVolume>,
    Without<super::shafts::WorldHaze>,
);

/// Meshes that take no shadow, smoke, and the world haze.
type Lookups<'w, 's> = (
    Query<'w, 's, (), With<bevy::light::NotShadowReceiver>>,
    Query<'w, 's, (), SmokeFog>,
    Query<'w, 's, (), With<super::shafts::WorldHaze>>,
);

/// Static groups and tree meshes share a shadow decision across cascades.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct SceneryCasters<'w, 's> {
    groups: Query<'w, 's, &'static Group>,
    trees: Query<
        'w,
        's,
        (
            Entity,
            &'static GlobalTransform,
            &'static super::scene::TreeLod,
        ),
    >,
    tree_meshes: Query<'w, 's, &'static super::scene::TreeCaster>,
    hidden: Local<'s, bevy::ecs::entity::EntityHashSet>,
}

impl SceneryCasters<'_, '_> {
    fn for_view(&mut self, cells: Option<&Cells>, eye: Option<Vec3>) {
        self.hidden.clear();
        for (id, root, lod) in &self.trees {
            if lod.shadowless
                || cells
                    .zip(eye)
                    .is_some_and(|(cells, eye)| cells.hides_trunk(eye, root.translation()))
            {
                self.hidden.insert(id);
            }
        }
    }

    fn hidden_tree(&self, mesh: Entity) -> bool {
        !self.hidden.is_empty()
            && self
                .tree_meshes
                .get(mesh)
                .is_ok_and(|tree| self.hidden.contains(&tree.0))
    }
}

// Filter Bevy's per-camera shadow lists. Keep nearby moving actors.
pub(super) fn shadow_detail(
    mut planes: Local<Vec<HalfSpace>>,
    cameras: Query<(&GlobalTransform, &Projection, &Frustum, &VisibleEntities), With<Camera3d>>,
    (non_receivers, fog, haze): Lookups,
    bounds: Query<(&Aabb, &GlobalTransform), Without<NoFrustumCulling>>,
    mut maps: Query<&mut Cells>,
    mut lights: Query<(
        &GlobalTransform,
        &bevy::light::Cascades,
        &bevy::light::CascadeShadowConfig,
        &mut bevy::camera::visibility::CascadesVisibleEntities,
    )>,
    mut scenery: SceneryCasters,
) {
    // Only Embassy has wall cells. The camera and sun still bound the
    // possible shadow receivers on maps without any buildings.
    let mut cells = maps.single_mut().ok();
    for (sun, cascades, config, mut visible) in &mut lights {
        for (camera, views) in &mut visible.entities {
            let Some(levels) = cascades.cascades.get(camera) else {
                continue;
            };
            let receiver = cameras.get(*camera).ok();
            scenery.for_view(
                cells.as_deref(),
                receiver.map(|(eye, ..)| eye.translation()),
            );
            let shaded = cells
                .as_deref_mut()
                .map(|cells| cells.shadow_mask(*sun.back()));
            // Smoke also receives shadows between mesh surfaces. The world
            // haze only does so along view rays, which never dip below both
            // the eye and the surface they end on.
            let bottom = match receiver {
                Some((eye, Projection::Perspective(_), _, visible)) if fog.is_empty() => {
                    receiver_floor(visible, &bounds, &non_receivers).map(|y| {
                        if haze.is_empty() {
                            y
                        } else {
                            y.min(eye.translation().y)
                        }
                    })
                }
                _ => None,
            };
            for (i, (view, level)) in views.iter_mut().zip(levels).enumerate() {
                planes.clear();
                if let Some(&far) = config.bounds.get(i)
                    && let Some((eye, Projection::Perspective(lens), frustum, _)) = receiver
                {
                    // The previous slice already samples this cascade in its blend band.
                    let near = if i == 0 {
                        0.
                    } else {
                        config.bounds[i - 1] * (1. - config.overlap_proportion)
                    };
                    let corners = lens
                        .get_frustum_corners(-near, -far)
                        .map(|p| eye.affine().transform_point3a(p));
                    let to_sun = Vec3A::from_vec4(level.world_from_cascade.z_axis);
                    let padding = caster_padding(level.texel_size);
                    if let Some(y) = bottom {
                        // Allow for vertex animation beyond the receiver bounds.
                        add_floor_planes(
                            &mut planes,
                            &corners,
                            to_sun,
                            frustum,
                            padding,
                            y - SWAY_MARGIN,
                        );
                    }
                    add_caster_planes(&mut planes, corners, to_sun, frustum, padding);
                }
                view.entities.retain(|&e| {
                    if scenery.hidden_tree(e) {
                        return false;
                    }
                    if !planes.is_empty()
                        && let Ok((aabb, transform)) = bounds.get(e)
                        && misses_receivers(&planes, aabb, transform)
                    {
                        return false;
                    }
                    !shaded.is_some_and(|mask| {
                        scenery
                            .groups
                            .get(e)
                            .is_ok_and(|g| mask[g.index] || g.diameter < level.texel_size)
                    })
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_part_reappears_immediately_when_a_corner_clears_the_wall() {
        let walls = [Wall {
            axis: 0,
            plane: 0.,
            lo: vec2(-2., 0.),
            hi: vec2(2., 3.),
        }];
        let eye = vec3(-4., 1.5, 0.);
        let mesh = Aabb::from_min_max(Vec3::splat(-0.5), Vec3::splat(0.5));
        let pose = GlobalTransform::from_translation(vec3(4., 1.5, 3.));
        let mut part = ModelVisibility::default();
        assert!(part.hidden(&walls, eye, &mesh, &pose));
        // The centre is still behind brick, but the far edge can now be seen.
        assert!(!part.hidden(&walls, eye + 0.5 * Vec3::Z, &mesh, &pose));
        let mut part = ModelVisibility::default();
        assert!(part.hidden(&walls, eye, &mesh, &pose));
        let turned = GlobalTransform::from_translation(vec3(4., 1.5, 3.5));
        assert!(!part.hidden(&walls, eye, &mesh, &turned));
        let mut part = ModelVisibility::default();
        assert!(part.hidden(&walls, eye, &mesh, &pose));
        assert!(!part.hidden(&[], eye, &mesh, &pose));
    }

    #[test]
    fn a_ridge_must_cover_both_sides_and_the_top_of_the_plant() {
        let mut terrain = crate::sim::maps::TerrainMesh {
            origin: [-16., -3.],
            cell_size: 1.,
            cols: 33,
            rows: 7,
            heights: vec![0.; 33 * 7],
            texture: crate::sim::maps::Texture::Soil,
            color: 0xffffff,
            uv_scale: 1.,
            wear: vec![],
        };
        let plant = Aabb::from_min_max(vec3(13.5, 0., -1.), vec3(14.5, 2., 1.));
        let eye = vec3(0., 1.6, 0.);
        for z in 0..7 {
            terrain.heights[z * 33 + 22] = 3.;
        }
        assert!(terrain_hides(&terrain, eye, plant));
        assert!(!terrain_hides(&terrain, eye + 4. * Vec3::Y, plant));
        assert!(!terrain_hides(&terrain, eye + 7. * Vec3::X, plant));
        // The centre ray is still blocked, but leaves can show through a gap.
        terrain.heights[2 * 33 + 22] = 0.;
        assert!(!terrain_hides(&terrain, eye, plant));
    }

    #[test]
    fn only_the_2d_compositor_loses_its_shadow_views() {
        use bevy::camera::primitives::{CascadesFrusta, Frustum};
        use bevy::ecs::system::RunSystemOnce;
        use bevy::light::{CascadeShadowConfigBuilder, Cascades};

        let mut world = World::new();
        let hud = world.spawn(Camera2d).id();
        let eye = world.spawn(Camera3d::default()).id();
        let other = world.spawn_empty().id();
        let mut views = CascadesFrusta::default();
        for camera in [hud, eye, other] {
            views.frusta.insert(camera, vec![Frustum::default()]);
        }
        let sun = world
            .spawn((
                CascadeShadowConfigBuilder::default().build(),
                Cascades::default(),
                views,
            ))
            .id();
        world.run_system_once(fit_shadows).unwrap();
        let views = &world.get::<CascadesFrusta>(sun).unwrap().frusta;
        assert!(!views.contains_key(&hud));
        assert!(views.contains_key(&eye));
        assert!(views.contains_key(&other));
    }

    #[test]
    fn shadow_fit_preserves_sun_rays_but_rejects_unused_map_edges() {
        use bevy::camera::primitives::{Frustum, Sphere};
        let light = Mat4::look_at_rh(vec3(16., 21., 14.), Vec3::ZERO, Vec3::Y);
        let clip = Mat4::orthographic_rh(-64., 64., -64., 64., 100., 0.1) * light;
        let mut frustum = Frustum(ViewFrustum::from_clip_from_world(&clip));
        let lens = PerspectiveProjection::default();
        let corners = lens.get_frustum_corners(-6., -20.);
        let toward_light = Vec3A::from(vec3(16., 21., 14.).normalize());
        let edge = Sphere {
            center: Vec3A::from(light.inverse().transform_point3(vec3(60., 0., -30.))),
            radius: 1.,
        };
        assert!(frustum.intersects_sphere(&edge, true));
        fit_receivers(&mut frustum, corners, 0.5);
        assert!(!frustum.intersects_sphere(&edge, true));
        let camera = lens.compute_frustum(&GlobalTransform::IDENTITY);
        let mut planes = Vec::new();
        add_caster_planes(&mut planes, corners, toward_light, &camera, 0.5);
        let cube = Aabb::from_min_max(Vec3::splat(-0.1), Vec3::splat(0.1));
        assert!(misses_receivers(
            &planes,
            &cube,
            &GlobalTransform::from_xyz(0., 0., -25.)
        ));
        // A rotated, stretched mesh crosses the far plane even though
        // its pivot sits outside. Never reject a box by its center alone.
        let crossing = Transform::from_xyz(0., 0., -25.)
            .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2))
            .with_scale(vec3(60., 1., 1.));
        assert!(!misses_receivers(&planes, &cube, &crossing.into()));
        for corner in corners {
            // A caster outside the camera can still shadow a corner.
            for center in [corner, corner + toward_light * 16.] {
                assert!(!misses_receivers(
                    &planes,
                    &cube,
                    &GlobalTransform::from_translation(center.into())
                ));
                assert!(frustum.intersects_sphere(
                    &Sphere {
                        center,
                        radius: 0.01
                    },
                    true
                ));
            }
        }
    }

    #[test]
    fn height_limit_keeps_casters_on_rays_from_the_floor() {
        let lens = PerspectiveProjection::default();
        let camera = lens.compute_frustum(&GlobalTransform::IDENTITY);
        let sun = Vec3A::new(1., 1., 0.).normalize();
        let corners = lens.get_frustum_corners(-6., -20.);
        let cube = Aabb::from_min_max(Vec3::splat(-0.1), Vec3::splat(0.1));
        let below = GlobalTransform::from_xyz(8., 0., -10.);
        let mut planes = Vec::new();
        add_caster_planes(&mut planes, corners, sun, &camera, 0.5);
        // This object's shadow enters the view only below the floor.
        assert!(!misses_receivers(&planes, &cube, &below));
        add_floor_planes(&mut planes, &corners, sun, &camera, 0.5, 0.);
        assert!(misses_receivers(&planes, &cube, &below));
        for corner in corners {
            let floor = Vec3A::new(corner.x, 0., corner.z);
            let caster = GlobalTransform::from_translation((floor + sun * 32.).into());
            assert!(!misses_receivers(&planes, &cube, &caster));
        }
    }

    #[test]
    fn only_a_fully_covered_group_is_hidden_from_both_sides() {
        let wall = Wall {
            axis: 2,
            plane: 0.,
            lo: vec2(-2., 0.),
            hi: vec2(2., 3.),
        };
        let eye = Bounds {
            lo: vec3(-1., 1., -5.),
            hi: vec3(1., 2., -3.),
        };
        let group = Bounds {
            lo: vec3(-1., 0., 3.),
            hi: vec3(1., 2., 5.),
        };
        assert!(wall.hides(eye, group));
        assert!(wall.hides(group, eye));
        // A peek around a jamb or over the wall must keep the entire group.
        for hi in [vec3(3., 2., 5.), vec3(1., 4., 5.)] {
            assert!(!wall.hides(eye, Bounds { hi, ..group }));
        }
        assert!(!wall.hides(eye, eye));
        assert!(!wall.hides(
            Bounds {
                hi: vec3(1., 2., -0.1),
                ..eye
            },
            group
        ));
    }

    #[test]
    fn distillery_shelters_the_eye_from_the_firs_but_the_street_does_not() {
        let map = crate::sim::Level::Embassy.build();
        let mut cells = Cells::new(&map.0);
        let room = vec3(-28.55, 1.65, -37.57);
        let fir = vec3(-11.7, -0.1, -38.0667);
        assert!(cells.hides_trunk(room, fir));
        assert!(!cells.hides_trunk(vec3(-22., 1.65, -37.57), fir));
        assert!(!cells.hides_trunk(room + Vec3::Y * 4., fir));
        cells.refresh_walls(&[]);
        assert!(!cells.hides_trunk(room, fir));
    }

    #[test]
    fn lintel_extends_a_jamb_but_never_bridges_a_doorway() {
        let panel = |x, y, w, h| Wall {
            axis: 2,
            plane: 0.,
            lo: vec2(x, y),
            hi: vec2(x + w, y + h),
        };
        let jamb = panel(-4., 0., 3., 2.);
        let lintel = panel(-4., 2., 8., 1.);
        let strip = jamb.joined(&lintel, 1).unwrap();
        assert_eq!(strip.hi.x, jamb.hi.x);
        assert_eq!(strip.hi.y, lintel.hi.y);
        assert!(jamb.joined(&panel(1., 0., 3., 2.), 0).is_none());
    }

    #[test]
    fn cached_umbra_tracks_sun_and_keeps_partly_lit_groups() {
        let mut cells = Cells::default();
        cells.walls.push(Wall {
            axis: 2,
            plane: 0.,
            lo: vec2(-2., 0.),
            hi: vec2(2., 4.),
        });
        let target = Bounds {
            lo: vec3(-1., 1., -5.),
            hi: vec3(1., 2., -3.),
        };
        cells.groups.extend([
            target,
            Bounds {
                hi: vec3(3., 2., -3.),
                ..target
            },
        ]);
        assert_eq!(cells.shadow_mask(Vec3::Z), [true, false]);
        assert_eq!(cells.shadow_mask(Vec3::NEG_Z), [false, false]);
        assert_eq!(cells.shadow_mask(Vec3::Y), [false, false]);
    }

    #[test]
    fn doorway_and_changed_camera_cell_remain_visible() {
        let mut cells = Cells::default();
        for z in [-6., 1.] {
            cells.walls.push(Wall {
                axis: 0,
                plane: 0.,
                lo: vec2(z, 0.),
                hi: vec2(z + 5., 4.),
            });
        }
        cells.groups.push(Bounds {
            lo: vec3(4., 1., -0.1),
            hi: vec3(5., 2., 0.1),
        });
        let blocked = vec3(-4., 1.7, -8.);
        assert!(cells.mask(blocked)(0));
        assert!(!cells.mask(vec3(-4., 1.7, 0.))(0));
        assert!(!cells.mask(vec3(-4., 10., -8.))(0));
        assert!(cells.mask(blocked)(0));
    }

    #[test]
    fn turning_reveals_new_groups_and_crossing_the_cache_limit_keeps_recent_cells() {
        let mut cells = Cells::default();
        cells.walls.push(Wall {
            axis: 2,
            plane: 0.,
            lo: vec2(-3., 0.),
            hi: vec2(3., 4.),
        });
        let g = Bounds {
            lo: vec3(0., 1., 3.),
            hi: vec3(1., 2., 4.),
        };
        cells.groups.extend([
            g,
            Bounds {
                lo: g.lo + Vec3::X * 20.,
                hi: g.hi + Vec3::X * 20.,
            },
        ]);
        let eye = vec3(0., 1.5, -4.);
        assert!(cells.mask(eye)(0));
        assert_eq!(cells.masks.values().next().unwrap(), &[Some(true), None]);
        assert!(!cells.mask(eye)(1));
        for i in 1..=128 {
            cells.mask(eye - Vec3::Z * (i as f32 * 2.))(0);
        }
        assert_eq!(cells.masks.len(), 128);
        assert_eq!(cells.order.len(), 128);
        assert!(cells.mask(eye)(0));
        assert_eq!(cells.masks.len(), 128);
    }

    #[test]
    fn embassy_alley_hides_static_props_but_never_an_untagged_actor() {
        use bevy::ecs::system::RunSystemOnce;
        let map = crate::sim::Level::Embassy.build();
        let mut world = World::new();
        let mut cells = Cells::new(&map.0);
        let mut visible = VisibleEntities::default();
        let meshes = visible.get_mut(TypeId::of::<Mesh3d>());
        for prop in &map.5.decorations {
            let mut commands = world.commands();
            let mut entity = commands.spawn_empty();
            cells.add(
                &mut entity,
                Vec3::from_array(prop.pos),
                Vec3::from_array(prop.size).length() * 0.5,
            );
            meshes.push(entity.id());
        }
        cells.index_rooms();
        assert!(!cells.rooms.is_empty());
        // Compare the coarse pass to the exhaustive visibility oracle, including
        // doorways and views from inside the building.
        let mut plain = Cells::new(&map.0);
        plain.groups.clone_from(&cells.groups);
        let count = cells.groups.len();
        for eye in [vec3(-20., 1.6, -13.), vec3(6., 1.6, 7.), vec3(0., 1.6, 0.)] {
            let mut reference = plain.mask(eye);
            let mut indexed = cells.mask(eye);
            for i in 0..count {
                assert_eq!(indexed(i), reference(i));
            }
        }
        assert!(
            cells
                .masks
                .values()
                .any(|mask| mask[count..].contains(&Some(true)))
        );
        world.flush();
        let actor = world.spawn_empty().id();
        meshes.push(actor);
        let before = meshes.len();
        world.spawn(cells);
        let camera = world
            .spawn((
                Camera3d::default(),
                GlobalTransform::from_translation(vec3(-20., 1.6, -13.)),
                visible,
            ))
            .id();
        world.run_system_once(cull).unwrap();
        let after = world
            .get::<VisibleEntities>(camera)
            .unwrap()
            .get(TypeId::of::<Mesh3d>());
        assert!(after.contains(&actor));
        assert!(after.len() > 1 && after.len() < before);
        println!(
            "Alley: {} of {} decorations hidden before frustum filtering",
            before - after.len(),
            before - 1
        );
    }
}
