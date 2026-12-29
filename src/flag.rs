//! Cloth flags that ripple in the breeze (#354).
//!
//! A map flag is a subdivided sheet hung from its hoist edge. Each frame every
//! row of cloth is followed from the pole outwards: it bends to and fro in
//! soft folds that travel to the fly end, and sags under its own weight when
//! the breeze drops. Rows keep their length, so the cloth never stretches
//! along them. The texture is drawn in code, so a flag needs no image asset.

use crate::sim::Player;
use crate::sim::maps::{FlagData, FlagDesign};
use bevy::asset::RenderAssetUsages;
use bevy::image::Image;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// Columns and rows of quads across a flag.
const COLS: usize = 48;
const ROWS: usize = 20;
/// Past this distance the cloth stops moving; it is a few pixels tall.
const STILL_BEYOND: f32 = 90.;

/// A flag's sheet, moved by [`wave`].
#[derive(Component)]
pub(super) struct Cloth {
    mesh: Handle<Mesh>,
    size: Vec2,
    phase: f32,
}

/// Spawns `flag` as a child of the map's visuals.
pub(super) fn spawn(
    commands: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    assets: &AssetServer,
    flag: &FlagData,
) {
    let size = Vec2::from_array(flag.size);
    let phase = flag.hoist[0] * 0.37 + flag.hoist[2] * 0.23;
    let mesh = meshes.add(sheet(size, 0., phase));
    let texture = match flag.design {
        FlagDesign::Us => assets.add(us_flag_image()),
    };
    let material = materials.add(StandardMaterial {
        base_color_texture: Some(texture),
        perceptual_roughness: 0.88,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(material),
        Transform::from_translation(Vec3::from_array(flag.hoist))
            .with_rotation(Quat::from_rotation_y(flag.yaw)),
        Cloth { mesh, size, phase },
    ));
}

/// Moves every flag within sight of the player.
pub(super) fn wave(
    time: Res<Time>,
    player: Res<Player>,
    flags: Query<(&GlobalTransform, &Cloth)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let eye = player.eye();
    let t = time.elapsed_secs();
    for (at, cloth) in &flags {
        if eye.distance(at.translation()) > STILL_BEYOND {
            continue;
        }
        let Some(mut mesh) = meshes.get_mut(&cloth.mesh) else {
            continue;
        };
        let (positions, normals) = cloth_vertices(cloth.size, t, cloth.phase);
        if let Some(VertexAttributeValues::Float32x3(p)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
        {
            *p = positions;
        }
        if let Some(VertexAttributeValues::Float32x3(n)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
        {
            *n = normals;
        }
    }
}

/// How hard the breeze blows at time `t`, from 0 (a lull) to 1 (a gust).
fn breeze(t: f32, phase: f32) -> f32 {
    let slow = (t * 0.37 + phase).sin() + 0.6 * (t * 0.83 + phase * 2.1).sin();
    0.5 + 0.5 * slow / 1.6
}

/// The direction the cloth runs in at fraction `u` (0 at the hoist, 1 at the
/// fly end) and `v` (0 at the top, 1 at the bottom) at time `t`.
fn heading(u: f32, v: f32, t: f32, phase: f32) -> Vec3 {
    use std::f32::consts::TAU;
    let wind = breeze(t, phase);
    // The pole holds the hoist flat; folds deepen over the first third.
    let free = (u * 3.).min(1.);
    let free = free * free * (3. - 2. * free);
    // Folds hang slanted, from the top of the hoist to the bottom of the fly.
    let main = (TAU * (1.75 * u - 0.42 * v) - t * 3.3 + phase).sin();
    let cross = (TAU * (0.9 * u + 0.55 * v) - t * 1.9 + phase * 1.7).sin();
    let flutter = (TAU * (4.1 * u - 0.8 * v) - t * 8.3 + phase * 0.6).sin();
    let sway = 0.16 * (t * 0.29 + phase).sin();
    let side =
        sway * u + free * ((0.92 - 0.22 * wind) * main + 0.26 * cross + 0.16 * wind * u * flutter);
    // Weight pulls the free end down, most of all in a lull.
    let sag = (0.62 - 0.34 * wind) * (0.35 + 0.65 * free) + 0.10 * free * cross;
    Vec3::new(side.cos() * sag.cos(), -sag.sin(), side.sin() * sag.cos())
}

/// The sheet's vertex positions and normals at time `t`, in the flag's
/// local space: +X runs from the hoist to the fly end, -Y down the hoist.
fn cloth_vertices(size: Vec2, t: f32, phase: f32) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
    let mut points = Vec::with_capacity((COLS + 1) * (ROWS + 1));
    let step = size.x / COLS as f32;
    for iy in 0..=ROWS {
        let v = iy as f32 / ROWS as f32;
        let mut p = Vec3::new(0., -v * size.y, 0.);
        points.push(p);
        for ix in 0..COLS {
            p += step * heading((ix as f32 + 0.5) / COLS as f32, v, t, phase);
            points.push(p);
        }
    }
    let at = |ix: usize, iy: usize| points[iy * (COLS + 1) + ix];
    let mut positions = Vec::with_capacity((COLS + 1) * (ROWS + 1));
    let mut normals = Vec::with_capacity((COLS + 1) * (ROWS + 1));
    for iy in 0..=ROWS {
        for ix in 0..=COLS {
            let p = at(ix, iy);
            let across = at((ix + 1).min(COLS), iy) - at(ix.saturating_sub(1), iy);
            let down = at(ix, (iy + 1).min(ROWS)) - at(ix, iy.saturating_sub(1));
            positions.push(p.to_array());
            normals.push(down.cross(across).normalize_or(Vec3::Z).to_array());
        }
    }
    (positions, normals)
}

fn sheet(size: Vec2, t: f32, phase: f32) -> Mesh {
    let (positions, normals) = cloth_vertices(size, t, phase);
    let mut uvs = Vec::with_capacity(positions.len());
    for iy in 0..=ROWS {
        for ix in 0..=COLS {
            uvs.push([ix as f32 / COLS as f32, iy as f32 / ROWS as f32]);
        }
    }
    let mut indices = Vec::with_capacity(COLS * ROWS * 6);
    for iy in 0..ROWS {
        for ix in 0..COLS {
            let a = (iy * (COLS + 1) + ix) as u32;
            let b = a + 1;
            let c = a + (COLS + 1) as u32;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

const US_RED: [u8; 4] = [0xB2, 0x22, 0x34, 0xFF];
const US_WHITE: [u8; 4] = [0xF2, 0xF2, 0xEE, 0xFF];
const US_BLUE: [u8; 4] = [0x3C, 0x3B, 0x6E, 0xFF];
/// Texture height in pixels; the width follows the flag's 1.9 ratio.
const US_HEIGHT: u32 = 260;

/// The colour of the US flag at `(x, y)`, both measured in hoist heights
/// from the top of the hoist (the official construction sheet's units).
fn us_flag_colour(x: f32, y: f32) -> [u8; 4] {
    const CANTON_W: f32 = 0.76;
    const CANTON_H: f32 = 7. / 13.;
    if x < CANTON_W && y < CANTON_H {
        // 50 stars in nine rows: six on the odd rows, five on the even.
        let row = ((y / (CANTON_H / 10.)) - 1.).round().clamp(0., 8.);
        let cy = (row + 1.) * CANTON_H / 10.;
        let step = CANTON_W / 12.;
        let first = if (row as u32).is_multiple_of(2) {
            1.
        } else {
            2.
        };
        let col = ((x / step - first) / 2.)
            .round()
            .clamp(0., if first == 1. { 5. } else { 4. });
        let cx = (first + 2. * col) * step;
        if in_star(x - cx, y - cy, 0.0616 / 2.) {
            return US_WHITE;
        }
        return US_BLUE;
    }
    if ((y * 13.).floor() as u32).is_multiple_of(2) {
        US_RED
    } else {
        US_WHITE
    }
}

/// Whether `(dx, dy)` lies in an upright five-pointed star of outer radius
/// `r` (+y points down, as on the texture).
pub(super) fn in_star(dx: f32, dy: f32, r: f32) -> bool {
    // Inner radius of a regular five-pointed star.
    let inner = r * 0.381_966;
    let corner = |k: usize| {
        let a = k as f32 * std::f32::consts::TAU / 10.;
        let radius = if k.is_multiple_of(2) { r } else { inner };
        Vec2::new(radius * a.sin(), -radius * a.cos())
    };
    // Even-odd crossing test against the ten corners.
    let mut inside = false;
    for i in 0..10 {
        let (a, b) = (corner(i), corner((i + 9) % 10));
        if (a.y > dy) != (b.y > dy) && dx < (b.x - a.x) * (dy - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}

/// The flag of the United States as an RGBA texture.
pub(super) fn us_flag_image() -> Image {
    let (w, h) = ((US_HEIGHT as f32 * 1.9) as u32, US_HEIGHT);
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for py in 0..h {
        for px in 0..w {
            let (x, y) = ((px as f32 + 0.5) / h as f32, (py as f32 + 0.5) / h as f32);
            data.extend_from_slice(&us_flag_colour(x, y));
        }
    }
    Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hoist_stays_on_the_pole_and_the_fly_end_waves() {
        let size = Vec2::new(1.9, 1.);
        let (a, _) = cloth_vertices(size, 0., 0.);
        let (b, normals) = cloth_vertices(size, 0.7, 0.);
        let fly = |p: &[[f32; 3]], iy: usize| p[iy * (COLS + 1) + COLS];
        let hoist = |p: &[[f32; 3]], iy: usize| p[iy * (COLS + 1)];
        let mut moved = 0.;
        for iy in 0..=ROWS {
            assert_eq!(hoist(&a, iy), hoist(&b, iy), "hoist row {iy} moved");
            assert_eq!(hoist(&a, iy)[2], 0.);
            moved += (fly(&a, iy)[2] - fly(&b, iy)[2]).abs();
        }
        assert!(moved / (ROWS + 1) as f32 > 0.02, "the fly end barely moves");
        // Over a minute the sheet stays close to its plane, sags but never
        // hangs straight down, and its rows keep their length.
        for i in 0..240 {
            let (cloth, _) = cloth_vertices(size, i as f32 * 0.25, 0.4);
            for p in &cloth {
                assert!(p[0] >= 0. && p[0] <= size.x && p[2].abs() < 0.35 * size.x);
                assert!(p[1] <= 0. && p[1] > -size.y - 0.65 * size.x);
            }
            let row: f32 = cloth[..=COLS]
                .windows(2)
                .map(|w| Vec3::from_array(w[0]).distance(Vec3::from_array(w[1])))
                .sum();
            assert!((row - size.x).abs() < 1e-3);
        }
        assert!(normals.iter().all(|n| Vec3::from_array(*n).is_normalized()));
    }
}
