//! Cloth flags that ripple in the breeze (#354).
//!
//! A map flag is a subdivided sheet hung from its hoist edge. Each frame a
//! travelling wave moves the sheet's vertices: the hoist edge stays on the
//! pole, the swing grows towards the fly end, and the fly end droops a
//! little. The texture is drawn in code, so a flag needs no image asset.

use crate::sim::Player;
use crate::sim::maps::{FlagData, FlagDesign};
use bevy::asset::RenderAssetUsages;
use bevy::image::Image;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// Columns and rows of quads across a flag.
const COLS: usize = 24;
const ROWS: usize = 12;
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

/// How far the cloth at fraction `u` (0 at the hoist, 1 at the fly end)
/// and `v` (0 at the top, 1 at the bottom) of `size` stands out of its
/// plane at time `t`.
fn ripple(size: Vec2, u: f32, v: f32, t: f32, phase: f32) -> f32 {
    // The pole holds the hoist edge; the free end swings most.
    let reach = u.powf(1.2);
    let gust = 0.75 + 0.25 * (t * 0.41 + phase).sin();
    let main = (u * 2.4 * std::f32::consts::TAU - t * 3.1 + v * 0.9 + phase).sin();
    let flutter = (u * 5.3 * std::f32::consts::TAU - t * 6.7 + v * 2.3 + phase * 1.7).sin();
    size.x * reach * gust * (0.055 * main + 0.012 * flutter)
}

/// The sheet's vertex positions and normals at time `t`, in the flag's
/// local space: +X runs from the hoist to the fly end, -Y down the hoist.
fn cloth_vertices(size: Vec2, t: f32, phase: f32) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
    let at = |ix: usize, iy: usize| {
        let (u, v) = (ix as f32 / COLS as f32, iy as f32 / ROWS as f32);
        let z = ripple(size, u, v, t, phase);
        // Waving takes up length, so the fly end comes in a little, and
        // its weight pulls it down.
        let x = u * size.x * (1. - 0.03 * u);
        let y = -v * size.y - 0.05 * size.y * u * u;
        Vec3::new(x, y, z)
    };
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
    fn the_us_flag_has_thirteen_stripes_and_fifty_stars() {
        // Stripes down the fly end: red, white, ..., red.
        for i in 0..13 {
            let want = if i % 2 == 0 { US_RED } else { US_WHITE };
            assert_eq!(
                us_flag_colour(1.5, (i as f32 + 0.5) / 13.),
                want,
                "stripe {i}"
            );
        }
        // Each star's centre is white and the canton between stars is blue.
        let (cw, ch) = (0.76f32, 7. / 13.);
        let mut stars = 0;
        for row in 0..9 {
            let cy = (row + 1) as f32 * ch / 10.;
            let cols: &[u32] = if row % 2 == 0 {
                &[1, 3, 5, 7, 9, 11]
            } else {
                &[2, 4, 6, 8, 10]
            };
            for &c in cols {
                let cx = c as f32 * cw / 12.;
                assert_eq!(us_flag_colour(cx, cy), US_WHITE, "star {row}/{c}");
                assert_eq!(
                    us_flag_colour(cx + cw / 24., cy),
                    US_BLUE,
                    "beside star {row}/{c}"
                );
                stars += 1;
            }
        }
        assert_eq!(stars, 50);
        assert_eq!(us_flag_colour(0.01, 0.01), US_BLUE, "the canton's corner");
        let img = us_flag_image();
        assert_eq!(img.width(), 494);
        assert_eq!(img.height(), US_HEIGHT);
    }

    #[test]
    fn a_star_has_five_points_and_notches_between_them() {
        let r = 1.;
        assert!(in_star(0., -0.95, r), "top point");
        assert!(!in_star(0., 0.95, r), "the bottom is a notch");
        assert!(in_star(0., 0., r), "centre");
        let notch = Vec2::from_angle(std::f32::consts::TAU / 10.).rotate(Vec2::new(0., -0.6));
        assert!(!in_star(notch.x, notch.y, r), "between two points");
    }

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
        // The sheet never stretches beyond its width or bulges far out.
        for p in &b {
            assert!(p[0] <= size.x + 1e-4 && p[2].abs() < 0.15 * size.x);
        }
        assert!(normals.iter().all(|n| Vec3::from_array(*n).is_normalized()));
    }
}
