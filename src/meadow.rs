//! Render-only meadow. Anchor batches to world tiles, never to the moving camera.
use super::*;
use crate::sim::maps::Texture;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::collections::HashMap;

const TILE: f32 = 8.;
const CLOSE_TILE: f32 = 5.;
const TUFTS: usize = 6;
// Suppress white grazing highlights on the broad faces of distant tufts.
const GRASS_REFLECTANCE: f32 = 0.105;
/// How tall the blades of a mown lawn stand, in metres.
const MOWN: f32 = 0.045;
const RADIUS: i32 = 7;

/// Dither each tile out by the distance to its centre, so the streamed square
/// thins into the ground instead of ending on a line (#256). Grass still
/// reaches as far as the six-tile square used to, and the fade is over before
/// the nearest tile the stream might not have built yet.
pub(super) fn fade() -> bevy::camera::visibility::VisibilityRange {
    bevy::camera::visibility::VisibilityRange {
        start_margin: 0.0..0.0,
        end_margin: 36.0..RADIUS as f32 * TILE - TILE / 2.,
        use_aabb: false,
    }
}

fn tile_centre(tile: IVec2) -> Vec3 {
    let c = (tile.as_vec2() + 0.5) * TILE;
    vec3(c.x, 0., c.y)
}

#[derive(Default)]
pub(super) struct Meadow {
    root: Option<Entity>,
    material: Option<Handle<StandardMaterial>>,
    tiles: HashMap<IVec2, Option<Entity>>,
    pending: Vec<IVec2>,
    center: Option<IVec2>,
    ground: Ground,
    close_center: Option<IVec2>,
    close: HashMap<IVec2, Option<Entity>>,
    blades: Option<Handle<foliage::Hedge>>,
}

pub(super) fn stream(
    mut commands: Commands,
    (map, detail): (Res<Range>, Res<scene::Detail>),
    root: Single<Entity, With<scene::Scenery>>,
    camera: Single<(Entity, &Transform), With<Camera3d>>,
    mut state: Local<Meadow>,
    (mut winds, mut meshes): (ResMut<Assets<foliage::Hedge>>, ResMut<Assets<Mesh>>),
    (mut materials, mut images): (ResMut<Assets<StandardMaterial>>, ResMut<Assets<Image>>),
) {
    let (eye, camera) = camera.into_inner();
    if state.root != Some(*root) {
        // Scenery owns the old tile entities and despawns them on map change.
        *state = Meadow {
            root: Some(*root),
            ..default()
        };
        if !map.0.iter().any(native_grass)
            && !map.5.collision_tri_materials.contains(&"grass")
            && !map
                .5
                .terrain
                .as_ref()
                .is_some_and(|t| t.texture == Texture::Soil)
        {
            return;
        }
        state.ground = Ground::new(&map);
        state.material = Some(materials.add(blade_material(images.add(blades()))));
        if cfg!(target_os = "macos") && *detail != scene::Detail::Performance {
            // The first close grass patch can arrive long after the map
            // loads. Compile its wind shader with the same vertex layout.
            let sample = Mesh::from(Rectangle::new(0.01, 0.01))
                .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.; 4]; 4]);
            let material = winds.add(close_material());
            commands
                .entity(eye)
                .with_child(scene::warmup(meshes.add(sample), material.clone()));
            state.blades = Some(material);
        }
    }
    let Some(material) = state.material.clone() else {
        return;
    };
    let center = (camera.translation.xz() / TILE).floor().as_ivec2();
    if state.center != Some(center) {
        state.center = Some(center);
        // Keep one spare ring so strafing across a boundary doesn't churn meshes.
        state.tiles.retain(|p, e| {
            if (*p - center).abs().max_element() <= RADIUS + 1 {
                return true;
            }
            if let Some(id) = e {
                commands.entity(*id).despawn();
            }
            false
        });
        state.pending.clear();
        for x in -RADIUS..=RADIUS {
            for z in -RADIUS..=RADIUS {
                let p = center + IVec2::new(x, z);
                if in_reach(p - center) && !state.tiles.contains_key(&p) {
                    state.pending.push(p);
                }
            }
        }
        state
            .pending
            .sort_by_key(|p| -(*p - center).length_squared());
    }
    // Build at most one close patch per frame. The wind shader sinks the
    // ribbons before the nearest missing patch (5 m), leaving filtered tufts.
    let near = (*detail != scene::Detail::Performance)
        .then(|| (camera.translation.xz() / CLOSE_TILE).floor().as_ivec2());
    if state.close_center != near {
        state.close_center = near;
        state.close.retain(|p, e| {
            if near.is_some_and(|c| (*p - c).abs().max_element() <= 1) {
                return true;
            }
            if let Some(id) = e {
                commands.entity(*id).despawn();
            }
            false
        });
    }
    if let Some(center) = near
        && state.close.len() < 9
    {
        let distance =
            |p: IVec2| ((p.as_vec2() + 0.5) * CLOSE_TILE).distance_squared(camera.translation.xz());
        let nearest = (-1..=1)
            .flat_map(|x| (-1..=1).map(move |y| center + IVec2::new(x, y)))
            .filter(|p| !state.close.contains_key(p))
            .min_by(|a, b| distance(*a).total_cmp(&distance(*b)));
        if let Some(p) = nearest {
            let mesh = patch::<true>(&map, p, &state.ground);
            let entity = mesh.map(|mesh| {
                let mat = state
                    .blades
                    .get_or_insert_with(|| winds.add(close_material()));
                commands
                    .spawn((
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(mat.clone()),
                        Transform::IDENTITY,
                        ChildOf(*root),
                        bevy::light::NotShadowCaster,
                    ))
                    .id()
            });
            state.close.insert(p, entity);
        }
    }
    // Bound sampling per frame even on very large downloaded levels.
    for _ in 0..2 {
        let Some(p) = state.pending.pop() else { break };
        let entity = patch::<false>(&map, p, &state.ground).map(|mesh| {
            // The fade's dither measures to the mesh origin, so put it at the tile.
            let centre = tile_centre(p);
            commands
                .spawn((
                    Mesh3d(meshes.add(mesh.translated_by(-centre))),
                    MeshMaterial3d(material.clone()),
                    foliage::MeadowGrass,
                    Transform::from_translation(centre),
                    ChildOf(*root),
                    bevy::light::NotShadowCaster,
                    fade(),
                ))
                .id()
        });
        state.tiles.insert(p, entity);
    }
}

fn close_material() -> foliage::Hedge {
    let mut mat = foliage::hedge_material();
    mat.base.double_sided = false;
    mat.base.reflectance = GRASS_REFLECTANCE;
    mat.base.perceptual_roughness = 1.;
    mat
}

/// Cut-out grass blades: fully rough, with the matte reflectance, so a
/// sunlit meadow does not glow white toward the sun (#809).
pub(super) fn blade_material(texture: Handle<Image>) -> StandardMaterial {
    StandardMaterial {
        base_color_texture: Some(texture),
        alpha_mode: AlphaMode::Mask(0.48),
        cull_mode: None,
        perceptual_roughness: 1.,
        reflectance: GRASS_REFLECTANCE,
        ..default()
    }
}

fn native_grass(s: &crate::sim::Solid) -> bool {
    !s.collision_only
        && (s.name == "grass"
            || s.name == "lawn"
            || (matches!(s.name, "ground" | "bank")
                && matches!(s.color, 0x74734b | 0x666739 | 0x5e7a3a)))
}

struct Seed(u32);
impl Seed {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / 16777216.
    }
}

// Sample the same field on either side of tile edges, including negative coordinates.
fn growth(p: Vec2) -> f32 {
    let cell = p.floor().as_ivec2();
    let t = p - p.floor();
    let w = t * t * (Vec2::splat(3.) - t * 2.);
    let sample = |c: IVec2| {
        let v = (c.x as u32).wrapping_mul(0x9e3779b9) ^ (c.y as u32).wrapping_mul(0x85ebca6b);
        Seed(v ^ (v >> 16)).next()
    };
    let row = |c| sample(c).lerp(sample(c + IVec2::X), w.x);
    row(cell).lerp(row(cell + IVec2::Y), w.y)
}

// Use the nearest possible camera position within the current cell, not
// the current eye. Keep half a tile of lead for the streaming queue.
fn in_reach(delta: IVec2) -> bool {
    let nearest = (delta.abs().as_vec2() - Vec2::splat(0.5)).max(Vec2::ZERO) * TILE;
    nearest.length_squared() <= (fade().end_margin.end + TILE * 0.5).powi(2)
}

#[derive(Default)]
struct Ground {
    // None means the ground can be a heightfield or imported triangles.
    lawns: Option<Vec<(Vec2, Vec2)>>,
    paths: Vec<(Vec3, Quat, Vec3)>,
    /// The Embassy's gardeners mow in stripes.
    striped: bool,
}

impl Ground {
    fn new(map: &Range) -> Self {
        let lawns = (map.5.terrain.is_none() && map.5.collision_trimesh.is_none()).then(|| {
            map.0
                .iter()
                .filter(|s| native_grass(s) || s.name == "grass")
                .map(|s| {
                    let half = Mat3::from_quat(s.pose.rotation).abs() * s.size.abs() * 0.5;
                    (
                        s.pose.translation.xz(),
                        half.xz() + Vec2::splat(TILE * 0.5 + 0.01),
                    )
                })
                .collect()
        });
        // Track overlays are invisible to the physics ray.
        let paths = map
            .5
            .decorations
            .iter()
            .filter(|d| {
                matches!(
                    d.material.texture,
                    Some(
                        Texture::Track
                            | Texture::Asphalt
                            | Texture::Paving
                            | Texture::Cobblestone
                            | Texture::Concrete
                    )
                )
            })
            .map(|d| {
                (
                    Vec3::from_array(d.pos),
                    Quat::from_array(d.rot).inverse(),
                    Vec3::from_array(d.size) * 0.5 + Vec3::splat(0.28),
                )
            })
            .collect();
        Self {
            lawns,
            paths,
            striped: map.3 == Level::Embassy,
        }
    }
}

const BLADES: usize = 12;
const NEAR: usize = 21;
const _: () = assert!(NEAR * NEAR * BLADES * 7 <= u16::MAX as usize);

#[derive(Default)]
struct Patch {
    positions: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    uv: Vec<[f32; 2]>,
    indices: Vec<u16>,
}

impl Patch {
    /// `mown` tells which way a mower laid the blades: 1 away, -1 back.
    fn crown(
        &mut self,
        rng: &mut Seed,
        (point, normal): (Vec3, Vec3),
        height: f32,
        lush: f32,
        mown: Option<&super::embassy_light::Turf>,
    ) {
        // Share a terrain sample within a small crown, projecting each
        // root onto its tangent plane. Two edges bend into a pointed tip.
        let count =
            (BLADES as f32 * (lush * 1.65 + rng.next() * 0.45 - 0.28).clamp(0., 1.)) as usize;
        for _ in 0..count {
            let dir = Vec2::from_angle(rng.next() * std::f32::consts::TAU);
            let mut offset = vec3(dir.x, 0., dir.y) * rng.next() * 0.135;
            offset.y = -offset.dot(normal) / normal.y;
            let root = point + offset - Vec3::Y * 0.009;
            let length = height * (0.55 + 0.65 * rng.next());
            let mut lean =
                (vec3(dir.x, 0., dir.y) * (0.22 + 0.94 * rng.next()) + Vec3::X * 0.18) * length;
            if let Some(turf) = mown {
                lean = lean * 0.45 + Vec3::NEG_Z * turf.lay * length * 0.55;
            }
            let side = vec3(-dir.y, 0., dir.x) * (0.002 + 0.0038 * rng.next());
            let mid = root + Vec3::Y * (length * 0.45) + lean * 0.09;
            let shoulder = root + Vec3::Y * (length * 0.84) + lean * 0.44;
            let tip = root + Vec3::Y * length + lean;
            let shade = 0.62 + 0.62 * rng.next();
            let dry = (1. - lush) * 0.44 + if rng.next() < 0.12 { 0.52 } else { 0. };
            let tint = if let Some(turf) = mown {
                // One blade in ten has gone to straw, more in a dry patch.
                let straw = if rng.next() < 0.10 + 0.35 * turf.dry {
                    0.6
                } else {
                    0.
                };
                laid(turf.lay).lerp(vec3(0.42, 0.36, 0.17), straw) * (0.75 + 0.4 * shade)
            } else {
                vec3(0.14, 0.24, 0.058).lerp(vec3(0.59, 0.48, 0.21), dry) * shade
            };
            let k = self.positions.len() as u16;
            let phase = rng.next() * 1.8;
            for (v, t) in [
                (root - side, 0.),
                (root + side, 0.),
                (mid - side * 0.87, 0.45),
                (mid + side * 0.87, 0.45),
                (shoulder - side * 0.48, 0.84),
                (shoulder + side * 0.48, 0.84),
                (tip, 1.),
            ] {
                self.positions.push(v.to_array());
                self.colors
                    .push((tint * (0.17 + t * 1.24)).extend(1.).to_array());
                self.uv.push([phase, t * length]);
            }
            for j in 0..5 {
                let i = k + j;
                self.indices.extend([i + j % 2, i + 1 - j % 2, i + 2]);
            }
        }
    }

    fn finish(self) -> Option<Mesh> {
        let Self {
            positions,
            colors,
            uv,
            indices,
        } = self;
        if positions.is_empty() {
            return None;
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            bevy::asset::RenderAssetUsages::RENDER_WORLD,
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; positions.len()]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        mesh.insert_indices(Indices::U16(indices));
        Some(mesh)
    }
}

/// The colour of a blade in a mown stripe: pale where it lies away, deep
/// green where it leans back.
fn laid(lay: f32) -> Vec3 {
    vec3(0.105, 0.170, 0.042).lerp(vec3(0.23, 0.32, 0.088), 0.5 + 0.5 * lay)
}

fn patch<const CLOSE: bool>(map: &Range, tile: IVec2, ground: &Ground) -> Option<Mesh> {
    let width = if CLOSE { CLOSE_TILE } else { TILE };
    let origin = tile.as_vec2() * width;
    let centre = origin + width * 0.5;
    if ground.lawns.as_ref().is_some_and(|lawns| {
        !lawns
            .iter()
            .any(|&(pos, half)| (centre - pos).abs().cmple(half).all())
    }) {
        return None;
    }
    let paths: Vec<_> = ground
        .paths
        .iter()
        .filter(|(pos, _, half)| {
            (pos.xz() - centre).length_squared() <= (TILE + half.length()).powi(2)
        })
        .collect();
    let mut rng =
        Seed((tile.x as u32).wrapping_mul(0x9e3779b9) ^ (tile.y as u32).wrapping_mul(0x85ebca6b));
    let mut patch = Patch::default();
    // Give each tuft its own ground sample. Pairs sharing a root made
    // conspicuous X shapes on short grass. Keep the mesh below 392 quads.
    let n = if CLOSE { NEAR } else { 19 };

    for i in 0..n * n {
        let p = origin
            + vec2((i % n) as f32 + rng.next(), (i / n) as f32 + rng.next()) * (width / n as f32);
        let Some(h) = map.ray(
            vec3(p.x, crate::sim::maps::MAX_COORD, p.y),
            Vec3::NEG_Y,
            2. * crate::sim::maps::MAX_COORD,
        ) else {
            continue;
        };
        if h.normal.y < 0.7
            || !(h.name == "grass"
                || map.0.get(h.surface).is_some_and(native_grass)
                || (h.surface == map.0.len()
                    && map
                        .5
                        .terrain
                        .as_ref()
                        .is_some_and(|t| t.texture == Texture::Soil)))
        {
            continue;
        }
        if paths
            .iter()
            .any(|&&(pos, inverse, half)| (inverse * (h.point - pos)).abs().cmple(half).all())
        {
            continue;
        }
        let angle = rng.next() * std::f32::consts::PI;
        let lawn = map.0.get(h.surface).is_some_and(|s| s.name == "lawn");
        let mown = (lawn && ground.striped && super::embassy_light::striped(h.point.z))
            .then(|| super::embassy_light::turf(h.point.xz()));
        let mut lush = growth(p * 0.37) * 0.65 + growth(p * 1.4) * 0.35;
        if let Some(turf) = &mown {
            // Fed and watered, though thinner where it dried out.
            lush = 0.52 + 0.28 * lush - 0.12 * turf.dry;
        } else if ground.striped && !lawn {
            // The railway bank is green and uncut.
            lush = 0.42 + 0.58 * lush;
        }
        let mut height = (0.045 + 0.29 * lush) * (0.68 + 0.55 * rng.next());
        // A kept lawn is mown short and even (#466).
        if lawn {
            height = MOWN.lerp(height, if mown.is_some() { 0.08 } else { 0.12 });
        }
        // Loose tufts would lie across short turf like straw.
        if !CLOSE && mown.is_some() {
            continue;
        }
        if CLOSE {
            patch.crown(&mut rng, (h.point, h.normal), height, lush, mown.as_ref());
            continue;
        }
        // Group colour and lean across neighbouring roots without repeating
        // a whole texture at each tile boundary.
        let drift = growth(p * 0.56 + vec2(3.2, 9.7));
        let tint = 0.48 + 0.24 * rng.next() + 0.32 * drift;
        let mut side =
            vec3(angle.cos(), 0., angle.sin()) * (0.14 + 0.17 * rng.next() + lush * 0.19);
        side.y = -side.dot(h.normal) / h.normal.y;
        let root = h.point - Vec3::Y * 0.018;
        // Gather the blades at the root and fan out at different heights.
        let lean = (rng.next() - 0.5) * 0.72 + (drift - 0.5) * 0.64;
        let tip = h.point
            + Vec3::Y * height * (1. - 0.55 * lean.abs())
            + side.cross(Vec3::Y).normalize() * lean * height;
        let spread = side * (0.62 + 0.26 * lean);
        let k = patch.positions.len() as u16;
        for v in [root - spread, root + spread, tip + side, tip - side] {
            patch.positions.push(v.to_array());
        }
        // Use a complete tuft, never a rectangular slice through live blades.
        let u = (rng.next() * TUFTS as f32).floor() / TUFTS as f32;
        let end = u + 1. / TUFTS as f32;
        let (u, end) = if lean < 0. { (end, u) } else { (u, end) };
        patch.uv.extend([[u, 1.], [end, 1.], [end, 0.], [u, 0.]]);
        let tip_color = [
            tint * (1.22 - 0.42 * lush),
            tint,
            tint * (0.73 + lush * 0.3),
            1.,
        ];
        let base = [tint * 0.65, tint * 0.68, tint * 0.55, 1.];
        patch.colors.extend([base, base, tip_color, tip_color]);
        patch.indices.extend([k, k + 1, k + 2, k, k + 2, k + 3]);
    }
    patch.finish()
}

// One shared sheet of bent, tapered blades, scattered clover and pale seed heads.
fn blades() -> Image {
    const W: usize = 256 * TUFTS;
    const H: usize = 192;
    let mut pixels = [103u8, 126, 54, 0].repeat(W * H);
    let mut rng = Seed(256);
    for i in 0..(82 * TUFTS) {
        let base = rng.next() * W as f32;
        // Vary the silhouette between upright clumps and swept, thinner sprays.
        let tuft = base as usize / (W / TUFTS);
        let sweep = [-48., 0., 44., -21., 24., 0.][tuft];
        let bend = sweep + (rng.next() - 0.5) * (112. + 13. * tuft as f32);
        let height = if i % 17 == 0 {
            184
        } else {
            (63. + rng.next() * 110.) as usize
        };
        let shade = 0.68 + 0.56 * rng.next();
        for y in 0..height {
            let t = y as f32 / height as f32;
            let x = base + bend * t * t;
            let seed = i % 17 == 0 && t > 0.91;
            // Cover subpixel tips and taper both ends of a seed head.
            let radius = if seed {
                1.65 * ((t - 0.91) * std::f32::consts::PI / 0.09).sin()
            } else {
                (2.1 + 0.18 * tuft as f32) * (1. - t) + 0.36
            };
            let span = radius.ceil() as i32 + 1;
            for dx in -span..=span {
                let alpha = (radius + 0.5 - (dx as f32 - x.fract()).abs()).clamp(0., 1.);
                let idx = ((H - 1 - y) * W + (x as i32 + dx).rem_euclid(W as i32) as usize) * 4;
                let coverage = (alpha * 255.) as u8;
                if coverage <= pixels[idx + 3] {
                    continue;
                }
                let b = shade * (0.52 + t * 0.65) * if dx < 0 { 0.83 } else { 1. };
                let rgb = if seed {
                    [205., 181., 104.]
                } else {
                    [153., 165., 82.]
                };
                pixels[idx..idx + 3].copy_from_slice(&rgb.map(|c| (c * b) as u8));
                pixels[idx + 3] = coverage;
            }
        }
    }
    for _ in 0..(5 * TUFTS) {
        let x = 12 + (rng.next() * (W - 24) as f32) as i32;
        let y = 110 + (rng.next() * 55.) as i32;
        for (u, v) in [(0, -6), (-6, 3), (6, 3)] {
            for dx in -5..=5 {
                for dy in -5..=5 {
                    if dx * dx + dy * dy <= 25 {
                        let k = ((y + v + dy) as usize * W + (x + u + dx) as usize) * 4;
                        pixels[k..k + 4].copy_from_slice(&[62, 100 + (5 - dy) as u8 * 3, 40, 255]);
                    }
                }
            }
        }
    }
    // Feather the sides of each tuft and break up the straight soil line.
    let width = W / TUFTS;
    for (i, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = i % width;
        let edge = x.min(width - 1 - x) as f32 / width as f32;
        let rise = 1. - (i / W) as f32 / H as f32;
        let margin = 0.015 + 0.115 * rise * rise;
        let fade = ((edge - margin) * 6.).clamp(0., 1.);
        let root = ((rise - 0.065 * rng.next()) * 9.).clamp(0., 1.);
        pixel[3] = (pixel[3] as f32 * fade * root) as u8;
    }
    Image::new(
        Extent3d {
            width: W as u32,
            height: H as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patch(map: &Range, tile: IVec2) -> Option<Mesh> {
        super::patch::<false>(map, tile, &Ground::new(map))
    }

    #[test]
    fn wind_leaves_roots_pinned_and_weights_both_edges_equally() {
        let mut patch = Patch::default();
        patch.crown(&mut Seed(4), (Vec3::Y * 18., Vec3::Y), 0.22, 1., None);
        assert_eq!(patch.uv.len(), BLADES * 7);
        for (points, weights) in patch
            .positions
            .as_chunks::<7>()
            .0
            .iter()
            .zip(patch.uv.as_chunks::<7>().0)
        {
            assert_eq!(weights[0][1], 0.);
            assert!(weights[6][1] > 0.);
            for (p, w) in points.iter().zip(weights) {
                assert_eq!(w[0], weights[0][0]);
                assert!((w[1] - (p[1] - points[0][1])).abs() < 0.00001);
            }
        }
    }

    #[test]
    fn tuft_edges_fade_before_the_texture_cut() {
        let image = blades();
        let width = image.width() as usize / TUFTS;
        let pixels = image.data.as_ref().unwrap();
        assert!(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] == 255)
        );
        for row in pixels.chunks_exact(width * 4) {
            assert_eq!(row[3], 0);
            assert_eq!(row[row.len() - 1], 0);
        }
    }

    #[test]
    fn stream_skips_only_fully_faded_corners() {
        assert!(!in_reach(IVec2::splat(RADIUS)));
        assert!(in_reach(IVec2::new(-RADIUS, 0)));
        for x in -RADIUS..=RADIUS {
            for z in -RADIUS..=RADIUS {
                let tile = IVec2::new(x, z);
                let centre = tile_centre(tile).xz();
                let nearest = centre.clamp(Vec2::ZERO, Vec2::splat(TILE));
                assert!(in_reach(tile) || fade().is_culled(centre.distance(nearest)));
            }
        }
    }

    #[test]
    fn embassy_ground_filter_preserves_grass() {
        let map = Level::Embassy.build();
        let ground = Ground::new(&map);
        let reference = Ground {
            lawns: None,
            paths: ground.paths.clone(),
            striped: ground.striped,
        };
        for x in -7..=6 {
            for z in -9..=6 {
                let tile = IVec2::new(x, z);
                let count = |g| super::patch::<false>(&map, tile, g).map(|m| m.count_vertices());
                assert_eq!(count(&ground), count(&reference), "{tile:?}");
            }
        }
    }
    #[test]
    fn imported_slope_only_grows_on_tagged_triangles() {
        use crate::sim::maps::{CollisionMesh, fixture};
        let mut file = fixture(Level::Range);
        file.decorations.clear();
        file.collision_mesh = Some(CollisionMesh {
            vertices: vec![[0., 10., 0.], [8., 12., 0.], [0., 10., 8.], [8., 12., 8.]],
            indices: vec![[0, 2, 1], [1, 2, 3]],
            materials: vec!["grass".into(), "stone".into()],
            tri_materials: vec![0, 1],
        });
        let map = file.to_range(Level::Range).unwrap();
        let tile = patch(&map, IVec2::ZERO).unwrap();
        let points = tile
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        let mut roots = std::collections::HashSet::new();
        for card in points.as_chunks::<4>().0 {
            let root = (Vec3::from_array(card[0]) + Vec3::from_array(card[1])) * 0.5;
            // Millimetre precision ignores rounding when averaging the two edges.
            assert!(
                roots.insert((root.xz() * 1000.).round().as_ivec2()),
                "overlapping grass tufts form a visible cross at {root}"
            );
            assert!(root.x + root.z <= 8.001);
            assert!((root.y + 0.018 - 10. - root.x * 0.25).abs() < 0.001);
        }
    }

    /// A lawn grows short, even blades where native grass grows long, and
    /// none on a flagstone laid in it (#466).
    #[test]
    fn a_lawn_is_mown_short_and_flagstones_stay_clear() {
        let heights = |name: &'static str, color: u32| {
            let mut map = Range::default();
            map.block(name, vec3(4., 0.003, 4.), vec3(8., 0.006, 8.), color);
            // A flagstone across the middle of the tile.
            map.block(
                "platform",
                vec3(4., 0.007, 4.),
                vec3(8., 0.014, 1.),
                0xb9b3a6,
            );
            let tile = patch(&map, IVec2::ZERO).expect("grass grows");
            let points = tile
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap()
                .to_vec();
            points
                .as_chunks::<4>()
                .0
                .iter()
                .map(|card| {
                    let root = (Vec3::from_array(card[0]) + Vec3::from_array(card[1])) * 0.5;
                    assert!(
                        (root.z - 4.).abs() > 0.5,
                        "a blade grows on the flagstone at {root}"
                    );
                    card[2][1] - (root.y + 0.018)
                })
                .fold(0f32, f32::max)
        };
        let lawn = heights("lawn", 0x5e7a3a);
        let meadow = heights("ground", 0x74734b);
        assert!(lawn <= 0.08, "lawn blades reach {lawn} m");
        assert!(meadow > 2. * lawn, "meadow {meadow} m, lawn {lawn} m");
    }

    #[test]
    fn the_meadow_fades_out_inside_the_streamed_square() {
        let fade = fade();
        // The camera can stand anywhere in its own tile. A tile whose centre is
        // closer than the end of the fade is always within RADIUS of it.
        let nearest_unbuilt = (RADIUS + 1) as f32 * TILE - TILE / 2.;
        assert!(fade.end_margin.end < nearest_unbuilt);
        // At the fade's end the outer ring is still built along the axes.
        let nearest_outer = RADIUS as f32 * TILE - TILE / 2.;
        assert!(fade.end_margin.end <= nearest_outer);
        // Grass is full out to where the old six-tile square always reached.
        assert!(fade.end_margin.start >= 6. * TILE - TILE / 2. - 8.);
        // Culling and the shader's dither both measure to the entity's
        // origin, which is the tile's centre.
        assert!(!fade.use_aabb);
        assert_eq!(tile_centre(IVec2::new(-1, 2)), vec3(-4., 0., 20.));
        assert!(!fade.is_culled(35.) && fade.is_culled(nearest_outer));
    }

    #[test]
    fn meadow_skips_range_track_and_embassy_paving() {
        let map = Level::Range.build();
        assert!(patch(&map, IVec2::new(0, -1)).is_none());
        let tile = IVec2::new(1, -1);
        let a = patch(&map, tile).unwrap();
        let b = patch(&map, tile).unwrap();
        assert_eq!(
            a.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3(),
            b.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3()
        );
        assert!(patch(&Level::Embassy.build(), IVec2::ZERO).is_none());
    }
}
