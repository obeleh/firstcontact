//! Street-art murals painted on walls (#520), as a graffiti piece (#643).
//!
//! A map mural is a flat face laid just off a wall. Its texture is painted
//! in code when the map loads, so a mural needs no image asset:
//!
//! - rough plaster in the wall's own colour, so unpainted margins match;
//! - a bubbly backdrop sprayed in bright cyan, violet and pink behind the
//!   piece, with a fuzzy overspray edge and star sparkles;
//! - a waving stars-and-stripes in saturated spray paint, shaded like a can
//!   fades, with a white keyline just inside a heavy black outline and a 3D
//!   block shadow dropping down and to the right;
//! - drips running down from the piece and the backdrop, and splatter.
//!
//! No lettering: the piece carries no game name (#643). A normal map built
//! from the same plaster and paint relief keeps the surface from looking
//! smooth. A mural themed `birds` is painted by `mural_birds.rs` instead
//! (#552).

#[path = "mural_birds.rs"]
mod birds;

use crate::sim::maps::{MuralData, MuralTheme};
use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageSampler};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// Texels per metre of wall.
const TEXELS_PER_M: f32 = 96.;
/// The widest texture a mural gets, so a huge wall stays affordable.
const MAX_TEXELS: f32 = 1536.;

/// How strongly the relief tips the normals.
const RELIEF: f32 = 6.;

/// Spray paint: saturated, as fresh cans give.
const RED: Vec3 = Vec3::new(0.78, 0.06, 0.08);
const WHITE: Vec3 = Vec3::new(0.92, 0.9, 0.86);
const NAVY: Vec3 = Vec3::new(0.04, 0.1, 0.42);
/// The outline, the keyline inside it and the block shadow's colour.
const OUTLINE: Vec3 = Vec3::new(0.02, 0.02, 0.025);
const KEYLINE: Vec3 = Vec3::new(0.95, 0.95, 0.92);
const SHADOW: Vec3 = Vec3::new(0.14, 0.03, 0.2);
/// The backdrop fades across the wall from cyan through violet to pink.
const CYAN: Vec3 = Vec3::new(0.02, 0.55, 0.75);
const VIOLET: Vec3 = Vec3::new(0.32, 0.08, 0.62);
const PINK: Vec3 = Vec3::new(0.85, 0.08, 0.45);
const YELLOW: Vec3 = Vec3::new(0.95, 0.75, 0.05);

/// The outline's width, in metres.
const OUTLINE_M: f32 = 0.07;
/// The keyline's width just inside the outline.
const KEYLINE_M: f32 = 0.025;
/// How far the block shadow drops, right and down.
const SHADOW_DROP: Vec2 = Vec2::new(0.16, 0.13);

/// Spawns `mural` as a child of the map's visuals.
pub(super) fn spawn(
    commands: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    assets: &AssetServer,
    mural: &MuralData,
) {
    let art = art(mural);
    let (colour, normal) = art.images();
    let mesh = panel(Vec2::from_array(mural.size), mural.cutout)
        .with_generated_tangents()
        .expect("a rectangle has indexed triangles and UVs");
    commands.spawn((
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color_texture: Some(assets.add(colour)),
            normal_map_texture: Some(assets.add(normal)),
            perceptual_roughness: 0.88,
            ..default()
        })),
        Transform::from_translation(Vec3::from_array(mural.pos))
            .with_rotation(Quat::from_rotation_y(mural.yaw)),
    ));
}

/// The mural's face, centred on the origin and facing +Z like a
/// `Rectangle`, less `cutout` (`[left, bottom, right, top]`) if it has one.
fn panel(size: Vec2, cutout: Option<[f32; 4]>) -> Mesh {
    let half = size / 2.;
    let [l, b, r, t] = cutout.unwrap_or([-half.x, -half.y, -half.x, -half.y]);
    let (xs, ys) = ([-half.x, l, r, half.x], [-half.y, b, t, half.y]);
    let (mut positions, mut uvs, mut indices) = (vec![], vec![], vec![]);
    for i in 0..3 {
        for j in 0..3 {
            let (x0, x1, y0, y1) = (xs[i], xs[i + 1], ys[j], ys[j + 1]);
            if x1 <= x0 || y1 <= y0 || (cutout.is_some() && (i, j) == (1, 1)) {
                continue;
            }
            let base = positions.len() as u32;
            for (x, y) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
                positions.push([x, y, 0.]);
                uvs.push([x / size.x + 0.5, 0.5 - y / size.y]);
            }
            indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    let normals = vec![[0., 0., 1.]; positions.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

/// Paints `mural`'s picture.
fn art(mural: &MuralData) -> Art {
    let size = Vec2::from_array(mural.size);
    match mural.theme {
        MuralTheme::Flag => paint(size, mural.wall, mural.seed),
        MuralTheme::Birds => birds::paint(size, mural.wall, mural.seed),
    }
}

/// A painted mural: linear colour and relief per texel, row by row from the
/// top-left corner.
pub(super) struct Art {
    pub width: u32,
    pub height: u32,
    pub colour: Vec<Vec3>,
    pub relief: Vec<f32>,
    /// Which texels carry paint rather than bare plaster.
    pub painted: Vec<bool>,
}

impl Art {
    fn images(&self) -> (Image, Image) {
        let extent = Extent3d {
            width: self.width,
            height: self.height,
            depth_or_array_layers: 1,
        };
        let mut colour = Vec::with_capacity(self.colour.len() * 4);
        for c in &self.colour {
            let srgb = Color::linear_rgb(c.x, c.y, c.z).to_srgba();
            colour.extend_from_slice(&srgb.to_u8_array());
        }
        let mut normal = Vec::with_capacity(self.relief.len() * 4);
        let (w, h) = (self.width as usize, self.height as usize);
        let at = |x: usize, y: usize| self.relief[y.min(h - 1) * w + x.min(w - 1)];
        for y in 0..h {
            for x in 0..w {
                let dx = at(x + 1, y) - at(x.saturating_sub(1), y);
                let dy = at(x, y + 1) - at(x, y.saturating_sub(1));
                // Texture +V runs down the wall, so a rise downwards tips
                // the normal up.
                let n = Vec3::new(-dx * RELIEF, dy * RELIEF, 1.).normalize();
                let e = |v: f32| ((v * 0.5 + 0.5) * 255.).round() as u8;
                normal.extend_from_slice(&[e(n.x), e(n.y), e(n.z), 255]);
            }
        }
        let image = |data, format| {
            let mut image = Image::new(
                extent,
                TextureDimension::D2,
                data,
                format,
                RenderAssetUsages::RENDER_WORLD,
            );
            image.sampler = ImageSampler::linear();
            image
        };
        (
            image(colour, TextureFormat::Rgba8UnormSrgb),
            image(normal, TextureFormat::Rgba8Unorm),
        )
    }
}

/// Paints a mural `size` metres across on a wall of colour `wall`.
/// `seed` varies the wave, wear, drips and splatter between murals.
pub(super) fn paint(size: Vec2, wall: u32, seed: u32) -> Art {
    let scale = TEXELS_PER_M.min(MAX_TEXELS / size.x.max(size.y));
    let (width, height) = (
        (size.x * scale).round().max(8.) as u32,
        (size.y * scale).round().max(8.) as u32,
    );
    let s = seed as f32 * 17.31;
    let base = srgb_hex(wall);
    let n = (width * height) as usize;
    let mut art = Art {
        width,
        height,
        colour: Vec::with_capacity(n),
        relief: Vec::with_capacity(n),
        painted: Vec::with_capacity(n),
    };
    let flag = FlagArea::new(size, s);
    for py in 0..height {
        for px in 0..width {
            // Metres from the top-left corner.
            let p = Vec2::new(px as f32 + 0.5, py as f32 + 0.5) / scale;
            let grain = fbm(p * 2.2 + s, 4);
            let fine = fbm(p * 19. + s * 1.3, 2);
            // The coarse and fine plaster, plus a sandy grit that only
            // shows in the relief.
            let plaster = 0.2 * grain + 0.08 * fine + 0.1 * fbm(p * 55. + s, 2);
            let mut colour = base * (0.84 + 0.22 * grain + 0.08 * fine);
            let mut relief = plaster;
            let paint = piece(&flag, p, size, s).or_else(|| splatter(p, size, s));
            let painted = paint.is_some();
            if let Some(paint) = paint {
                // Spray paint is thin: the plaster's grain still shades it.
                colour = paint * (0.92 + 0.1 * fine + 0.06 * (grain - 0.5));
                relief += 0.05;
            }
            art.colour.push(colour);
            art.relief.push(relief * 2.5);
            art.painted.push(painted);
        }
    }
    art
}

/// The paint the piece puts at `p`, front layer first: the flag's fill and
/// keyline, its outline, the block shadow, drips, then the backdrop.
fn piece(flag: &FlagArea, p: Vec2, size: Vec2, s: f32) -> Option<Vec3> {
    let d = flag.distance(p, s);
    if d < 0. {
        if -d < KEYLINE_M {
            return Some(KEYLINE);
        }
        let paint = flag.colour(p, s)?;
        return Some(paint * flag.spray(p, s) + shine(flag, p));
    }
    if d < OUTLINE_M {
        return Some(OUTLINE);
    }
    // The block shadow: the outlined flag moved right and down.
    if flag.distance(p - SHADOW_DROP, s) < OUTLINE_M {
        let t = ((p.y - flag.top) / flag.h).clamp(0., 1.);
        return Some(SHADOW * (0.8 + 0.4 * t));
    }
    if let Some(drip) = flag.drip(p, s) {
        return Some(drip);
    }
    let reach = backdrop_reach(p, s);
    let tint = backdrop(p, size);
    if d < reach {
        if let Some(star) = sparkle(p, s) {
            return Some(star);
        }
        // Brightest near the piece, as the can was held closest there.
        let near = 1. - (d / reach).clamp(0., 1.);
        let mist = fbm(p * 40. + s * 3.1, 2);
        // A fuzzy overspray edge: speckles thin out over the last 8 cm.
        let edge = ((reach - d) / 0.08).clamp(0., 1.);
        if mist < 1.0 - edge * 0.8 - 0.15 {
            return None;
        }
        return Some(tint * (0.7 + 0.45 * near));
    }
    // Drips run down from the backdrop's lower edge.
    backdrop_drip(flag, p, s).map(|_| tint * 0.75)
}

/// How far the backdrop spreads beyond the outline at `p`: lumpy, so it
/// reads as overlapping bubbles of spray.
fn backdrop_reach(p: Vec2, s: f32) -> f32 {
    0.3 + 0.28 * fbm(p * 1.3 + s * 0.7, 2) + 0.06 * (p.x * 3.1 + s).sin()
}

/// The backdrop's colour at `p`: cyan at the left, violet, then pink.
fn backdrop(p: Vec2, size: Vec2) -> Vec3 {
    let t = (p.x / size.x + 0.15 * (p.y / size.y - 0.5)).clamp(0., 1.);
    if t < 0.5 {
        CYAN.lerp(VIOLET, t * 2.)
    } else {
        VIOLET.lerp(PINK, t * 2. - 1.)
    }
}

/// A drip run down from the backdrop below the piece, if one covers `p`.
fn backdrop_drip(flag: &FlagArea, p: Vec2, s: f32) -> Option<()> {
    let column = (p.x / 0.09).floor();
    let k = column * 5.7 + s * 0.3;
    if hash(k) < 0.6 {
        return None;
    }
    let x = (column + 0.5) * 0.09;
    let u = (x - flag.left) / flag.w;
    if !(-0.05..1.05).contains(&u) {
        return None;
    }
    let (dy, _) = flag.wave(u.clamp(0., 1.), s);
    let start = flag.top + flag.h + dy + OUTLINE_M + 0.2;
    let length = 0.2 + 0.7 * hash(k + 1.3).powi(2);
    let t = (p.y - start) / length;
    let half = 0.012 * (1. - 0.5 * t.clamp(0., 1.)) + if t > 0.93 { 0.006 } else { 0. };
    ((0. ..=1.).contains(&t) && (p.x - x).abs() < half).then_some(())
}

/// A four-point star of white sparkle in the backdrop, if one covers `p`.
fn sparkle(p: Vec2, s: f32) -> Option<Vec3> {
    let cell = 0.7;
    let (cx, cy) = ((p.x / cell).floor(), (p.y / cell).floor());
    let k = cx * 13.1 + cy * 71.3 + s;
    if hash(k) > 0.35 {
        return None;
    }
    let centre = Vec2::new(
        cx + 0.2 + 0.6 * hash(k + 0.7),
        cy + 0.2 + 0.6 * hash(k + 1.9),
    ) * cell;
    let r = 0.06 + 0.08 * hash(k + 2.6);
    let q = (p - centre).abs() / r;
    // Two thin crossed spikes and a bright core.
    let spikes = q.x * q.y < 0.012 && q.x + q.y < 1.;
    (spikes || q.length() < 0.15).then_some(WHITE)
}

/// Short white highlight strokes across the fill, as a writer adds last.
fn shine(flag: &FlagArea, p: Vec2) -> Vec3 {
    let u = (p.x - flag.left) / flag.w;
    let v = (p.y - flag.top) / flag.h;
    // Two diagonal glints near the top left, and one near the bottom right.
    let glint = |u0: f32, v0: f32, len: f32| {
        let along = (u - u0) * 0.7 + (v - v0) * 0.7;
        let across = ((u - u0) * 0.7 - (v - v0) * 0.7).abs();
        (0. ..len).contains(&along) && across < 0.006
    };
    if glint(0.06, 0.1, 0.06) || glint(0.08, 0.06, 0.04) || glint(0.86, 0.78, 0.07) {
        Vec3::splat(0.6)
    } else {
        Vec3::ZERO
    }
}

/// Where the flag is painted: a rectangle with a ragged edge, bent by a
/// travelling wave so it reads as cloth in the wind.
struct FlagArea {
    left: f32,
    top: f32,
    w: f32,
    h: f32,
}

impl FlagArea {
    fn new(size: Vec2, _s: f32) -> Self {
        // Room all round for the outline, shadow and backdrop.
        let w = size.x * 0.7;
        let h = (w / 1.9).min(size.y * 0.52);
        Self {
            left: (size.x - w) / 2. - SHADOW_DROP.x / 2.,
            top: (size.y - h) / 2. - 0.15 * size.y,
            w,
            h,
        }
    }

    /// Metres from `p` to the flag's ragged edge: negative inside.
    fn distance(&self, p: Vec2, s: f32) -> f32 {
        let (u, v, _) = self.local(p, s);
        let (x, y) = (u * self.w, v * self.h);
        let outside = Vec2::new((-x).max(x - self.w).max(0.), (-y).max(y - self.h).max(0.));
        let inside = x.min(self.w - x).min(y).min(self.h - y);
        let rag = 0.012 * (fbm(p * 9. + s, 2) - 0.5);
        if outside == Vec2::ZERO {
            -inside + rag
        } else {
            outside.length() + rag
        }
    }

    /// How a spray can shades the fill: lighter towards the top, darker
    /// in the waves' troughs, with a fine mist of grain.
    fn spray(&self, p: Vec2, s: f32) -> f32 {
        let (_, v, light) = self.local(p, s);
        let mist = fbm(p * 60. + s * 2.7, 2);
        1.08 - 0.22 * v.clamp(0., 1.) + 0.18 * light + 0.1 * (mist - 0.5)
    }

    /// The wave's vertical offset at fraction `u` across the flag, in
    /// metres, and how much the cloth faces the light there.
    fn wave(&self, u: f32, s: f32) -> (f32, f32) {
        let a = u * 2.3 * std::f32::consts::TAU + s;
        (self.h * 0.07 * u.powf(0.8) * a.sin(), a.cos() * u.powf(0.8))
    }

    /// The flag's own coordinates at wall point `p`: `0..1` across from the
    /// hoist and down from the top, with how lit the cloth is.
    fn local(&self, p: Vec2, s: f32) -> (f32, f32, f32) {
        let u = (p.x - self.left) / self.w;
        let (dy, light) = self.wave(u.clamp(0., 1.), s);
        (u, (p.y - self.top - dy) / self.h, light)
    }

    /// The flag's own paint at `p`, if `p` lies on it.
    fn colour(&self, p: Vec2, s: f32) -> Option<Vec3> {
        let (u, v, _) = self.local(p, s);
        if !(0. ..=1.).contains(&u) || !(0. ..=1.).contains(&v) {
            return None;
        }
        let shade = 1.;
        const CANTON_W: f32 = 0.4;
        const CANTON_H: f32 = 7. / 13.;
        if u < CANTON_W && v < CANTON_H {
            // Fifty stars in nine staggered rows, as on the flag.
            let (cx, cy) = (u / CANTON_W * 12., v / CANTON_H * 10.);
            let row = (cy - 1.).round().clamp(0., 8.);
            let first = if (row as u32).is_multiple_of(2) {
                1.
            } else {
                2.
            };
            let col = ((cx - first) / 2.)
                .round()
                .clamp(0., if first == 1. { 5. } else { 4. });
            let (dx, dy) = (cx - (first + 2. * col), cy - (row + 1.));
            // Star cells are wider than tall; measure in canton heights.
            let aspect = (CANTON_W * self.w / 12.) / (CANTON_H * self.h / 10.);
            if super::flag::in_star(dx * aspect, dy, 0.62) {
                return Some(WHITE * shade);
            }
            return Some(NAVY * shade);
        }
        let stripe = (v * 13.).floor() as i32;
        Some(if stripe % 2 == 0 { RED } else { WHITE } * shade)
    }

    /// A drip of paint run down from the flag's lower edge, if one covers
    /// `p`.
    fn drip(&self, p: Vec2, s: f32) -> Option<Vec3> {
        // One possible drip per 6 cm column.
        let column = (p.x / 0.06).floor();
        let h = hash(column + s);
        if h < 0.55 {
            return None;
        }
        let x = (column + 0.3 + 0.4 * hash(column * 1.7 + s)) * 0.06;
        let width = 0.008 + 0.01 * hash(column * 2.3 + s);
        let u = (x - self.left) / self.w;
        if !(0.02..0.98).contains(&u) {
            return None;
        }
        let (dy, _) = self.wave(u, s);
        let start = self.top + self.h + dy + OUTLINE_M - 0.01;
        let length = 0.15 + 0.9 * hash(column * 3.1 + s).powi(2);
        let t = (p.y - start) / length;
        // Thins out as it runs, and ends in a bead.
        let half = width * (1. - 0.6 * t.clamp(0., 1.)) + if t > 0.95 { width * 0.4 } else { 0. };
        if !(0. ..=1.).contains(&t) || (p.x - x).abs() > half {
            return None;
        }
        // The bottom stripe is red.
        Some(RED * 0.92)
    }
}

/// A fleck of thrown paint near the wall's ends, if one covers `p`.
fn splatter(p: Vec2, size: Vec2, s: f32) -> Option<Vec3> {
    let cell = 0.22;
    let (cx, cy) = ((p.x / cell).floor(), (p.y / cell).floor());
    let k = cx * 31.7 + cy * 7.3 + s;
    // Thrown at both ends of the flag, rarely in the middle.
    let end = (p.x / size.x - 0.5).abs() * 2.;
    if hash(k) > 0.15 + 0.5 * end.powi(2) {
        return None;
    }
    let centre = Vec2::new(cx + hash(k + 1.1), cy + hash(k + 2.3)) * cell;
    let r = 0.012 + 0.035 * hash(k + 3.7).powi(3);
    if p.distance(centre) > r {
        return None;
    }
    let colours = [RED, WHITE, CYAN, PINK, YELLOW];
    Some(colours[(hash(k + 4.9) * colours.len() as f32) as usize % colours.len()])
}

/// Linear colour of `0xRRGGBB`.
fn srgb_hex(hex: u32) -> Vec3 {
    let [r, g, b] = [16, 8, 0].map(|s| ((hex >> s) & 0xff) as u8);
    let c = Color::srgb_u8(r, g, b).to_linear();
    Vec3::new(c.red, c.green, c.blue)
}

/// A fixed pseudo-random value in `0..1` for `k`.
fn hash(k: f32) -> f32 {
    ((k * 12.9898).sin() * 43_758.547).fract().abs()
}

/// Smooth value noise in `0..1`.
fn noise(p: Vec2) -> f32 {
    let (i, f) = (p.floor(), p.fract_gl());
    let at = |dx: f32, dy: f32| hash(i.x + dx + (i.y + dy) * 57.13);
    let u = f * f * (Vec2::splat(3.) - 2. * f);
    let top = at(0., 0.) + (at(1., 0.) - at(0., 0.)) * u.x;
    let bottom = at(0., 1.) + (at(1., 1.) - at(0., 1.)) * u.x;
    top + (bottom - top) * u.y
}

/// `octaves` of value noise, each twice as fine and half as strong.
fn fbm(p: Vec2, octaves: u32) -> f32 {
    let (mut sum, mut amp, mut norm, mut q) = (0., 0.5, 0., p);
    for _ in 0..octaves {
        sum += amp * noise(q);
        norm += amp;
        amp *= 0.5;
        q = q * 2.03 + Vec2::splat(1.7);
    }
    sum / norm
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    /// The mesh's triangles as corner positions and UVs.
    fn triangles(mesh: &Mesh) -> Vec<[(Vec3, Vec2); 3]> {
        let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions")
        };
        let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("uvs")
        };
        let corner = |i: usize| (Vec3::from_array(pos[i]), Vec2::from_array(uv[i]));
        let index: Vec<usize> = mesh.indices().unwrap().iter().collect();
        index
            .chunks(3)
            .map(|t| [corner(t[0]), corner(t[1]), corner(t[2])])
            .collect()
    }

    fn area(t: &[(Vec3, Vec2); 3]) -> f32 {
        (t[1].0 - t[0].0).cross(t[2].0 - t[0].0).z / 2.
    }

    #[test]
    fn a_plain_panel_matches_a_rectangle() {
        let size = Vec2::new(7., 5.);
        let mine = triangles(&panel(size, None));
        let theirs = triangles(&Mesh::from(Rectangle::from_size(size)));
        let total = |ts: &[[(Vec3, Vec2); 3]]| ts.iter().map(area).sum::<f32>();
        assert!((total(&mine) - 35.).abs() < 1e-3 && (total(&theirs) - 35.).abs() < 1e-3);
        // Every corner has the UV a rectangle gives the same point.
        let uv_at = |p: Vec3| {
            theirs
                .iter()
                .flatten()
                .find(|(q, _)| q.distance(p) < 1e-4)
                .map(|&(_, uv)| uv)
        };
        for &(p, uv) in mine.iter().flatten() {
            assert_eq!(uv_at(p), Some(uv), "{p}");
        }
    }

    #[test]
    fn a_cutout_leaves_a_doorway_unpainted() {
        let size = Vec2::new(16., 8.);
        let door = [-5.45, -4., -4.55, -1.9];
        let ts = triangles(&panel(size, Some(door)));
        // Front-facing, and the face less the doorway.
        assert!(ts.iter().all(|t| area(t) > 0.));
        let total: f32 = ts.iter().map(area).sum();
        assert!((total - (128. - 0.9 * 2.1)).abs() < 1e-3, "{total}");
        for t in &ts {
            let c = (t[0].0 + t[1].0 + t[2].0) / 3.;
            let inside = c.x > door[0] && c.x < door[2] && c.y > door[1] && c.y < door[3];
            assert!(!inside, "a triangle covers the doorway at {c}");
            // The UVs still map the whole face onto the whole texture.
            for &(p, uv) in t {
                let want = Vec2::new(p.x / size.x + 0.5, 0.5 - p.y / size.y);
                assert!(uv.abs_diff_eq(want, 1e-5));
            }
        }
    }

    fn at(art: &Art, x: f32, y: f32) -> usize {
        let px = (x * art.width as f32) as usize;
        let py = (y * art.height as f32) as usize;
        py * art.width as usize + px
    }

    /// The garage block's west wall on Embassy, as the map paints it.
    const SIZE: Vec2 = Vec2::new(7., 5.);
    const WALL: u32 = 0x8f6d50;

    fn mural() -> Art {
        paint(SIZE, WALL, 7)
    }

    const S: f32 = 7. * 17.31;

    /// How much of the box `x0..x1` by `y0..y1` (fractions of the wall) the
    /// mural paints.
    fn painted_in(art: &Art, x0: f32, x1: f32, y0: f32, y1: f32) -> f32 {
        let (w, h) = (art.width as usize, art.height as usize);
        let (xs, ys) = (
            (x0 * w as f32) as usize..(x1 * w as f32) as usize,
            (y0 * h as f32) as usize..(y1 * h as f32) as usize,
        );
        let total = xs.len() * ys.len();
        let painted = ys
            .flat_map(|y| xs.clone().map(move |x| y * w + x))
            .filter(|&i| art.painted[i])
            .count();
        painted as f32 / total as f32
    }

    fn flag() -> FlagArea {
        FlagArea::new(SIZE, S)
    }

    #[test]
    fn the_flag_shows_stripes_and_a_starred_canton_in_spray_paint() {
        let art = mural();
        let flag = flag();
        let sample = |u: f32, v: f32| {
            flag.colour(Vec2::new(flag.left + u * flag.w, flag.top + v * flag.h), S)
        };
        // Top-left is the navy canton.
        let canton = sample(0.03, 0.03).unwrap();
        assert!(canton.z > canton.x, "{canton}");
        // Somewhere in the canton there are white stars.
        let stars = (0..400)
            .filter(|i| {
                let c = sample(0.4 * (*i % 20) as f32 / 20., 0.5 * (*i / 20) as f32 / 20.);
                c.is_some_and(|c| c.x > 0.6)
            })
            .count();
        assert!(stars > 20, "{stars}");
        // Spray paint is saturated: the red is clearly redder than brick.
        assert!(RED.x > 4. * RED.y.max(RED.z), "{RED}");
        // The piece and its backdrop cover most of the wall.
        assert!(art.painted.iter().filter(|p| **p).count() > art.painted.len() / 2);
    }

    #[test]
    fn a_black_outline_and_white_keyline_frame_the_flag() {
        let size = SIZE;
        let flag = flag();
        // Walk left from the flag's middle out across its edge.
        let y = flag.top + flag.h * 0.5;
        let mut seen = Vec::new();
        let mut x = flag.left + 0.3;
        while x > flag.left - 0.15 {
            let paint = piece(&flag, Vec2::new(x, y), size, S);
            if seen.last() != Some(&paint) {
                seen.push(paint);
            }
            x -= 0.003;
        }
        let keyline = seen.iter().position(|c| *c == Some(KEYLINE));
        let outline = seen.iter().position(|c| *c == Some(OUTLINE));
        assert!(
            matches!((keyline, outline), (Some(k), Some(o)) if k < o),
            "{seen:?}"
        );
    }

    #[test]
    fn a_block_shadow_drops_below_and_right_of_the_piece() {
        let size = SIZE;
        let flag = flag();
        // Just past the outline at the bottom-right corner.
        let corner = Vec2::new(flag.left + flag.w, flag.top + flag.h);
        let shadowed = (0..40)
            .filter(|i| {
                let p = corner + Vec2::new(-0.3 + 0.01 * *i as f32, OUTLINE_M + 0.06);
                piece(&flag, p, size, S).is_some_and(|c| (c - SHADOW).abs().max_element() < 0.1)
            })
            .count();
        assert!(shadowed > 10, "{shadowed}");
        // None above the top edge, where the shadow does not fall.
        let above = Vec2::new(flag.left + flag.w * 0.5, flag.top - OUTLINE_M - 0.04);
        assert_ne!(
            piece(&flag, above, size, S).map(|c| c == SHADOW),
            Some(true)
        );
    }

    #[test]
    fn a_bright_backdrop_fades_from_cyan_to_pink_and_leaves_bare_margins() {
        let size = SIZE;
        assert_eq!(backdrop(Vec2::ZERO, size), CYAN);
        assert_eq!(backdrop(Vec2::new(size.x, size.y / 2.), size), PINK);
        let art = mural();
        // The corners stay bare plaster, so the wall frames the piece.
        assert!(!art.painted[at(&art, 0.01, 0.99)]);
        assert!(!art.painted[at(&art, 0.99, 0.99)]);
    }

    #[test]
    fn the_piece_carries_no_lettering() {
        // #520 tagged FIRST CONTACT along the bottom and FC in the top-right
        // corner; #643 removed both. Only stray flecks of splatter land in
        // the old tag's band.
        let art = mural();
        let bottom = painted_in(&art, 0.1, 0.9, 0.84, 0.97);
        assert!(bottom < 0.03, "{bottom}");
        // Everything painted is the piece (with its backdrop and drips) or
        // a fleck of splatter: no other layer, such as lettering, paints.
        let flag = flag();
        let scale = art.width as f32 / SIZE.x;
        for (i, &painted) in art.painted.iter().enumerate() {
            let (x, y) = (i % art.width as usize, i / art.width as usize);
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / scale;
            let layers = piece(&flag, p, SIZE, S).or_else(|| splatter(p, SIZE, S));
            assert_eq!(painted, layers.is_some(), "{p}");
        }
    }

    #[test]
    fn the_wall_has_relief_so_it_is_not_smooth() {
        let art = mural();
        let (lo, hi) = art
            .relief
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), &r| (lo.min(r), hi.max(r)));
        assert!(hi - lo > 0.2, "{lo} {hi}");
        let (_, normal) = art.images();
        let data = normal.data.unwrap();
        let tilted = data.chunks(4).filter(|n| n[2] < 250).count();
        assert!(tilted > data.len() / 4 / 4, "{tilted}");
    }

    #[test]
    fn unpainted_plaster_keeps_the_walls_colour() {
        let art = mural();
        let base = srgb_hex(WALL);
        let bare: Vec<_> = art
            .colour
            .iter()
            .zip(&art.painted)
            .filter(|(_, p)| !**p)
            .map(|(c, _)| *c)
            .collect();
        let mean = bare.iter().sum::<Vec3>() / bare.len() as f32;
        assert!((mean - base).abs().max_element() < 0.04, "{mean} vs {base}");
    }
}
