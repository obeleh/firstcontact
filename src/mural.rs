//! Street-art murals painted on walls (#520).
//!
//! A map mural is a flat face laid just off a wall. Its texture is painted
//! in code when the map loads, so a mural needs no image asset:
//!
//! - rough plaster in the wall's own colour, so unpainted margins match;
//! - a large waving stars-and-stripes in muted, weathered colours, with
//!   the plaster showing through where the paint has worn;
//! - drips running down from the flag, and splatter around it;
//! - a blocky outlined tag along the bottom, drawn with the sign font.
//!
//! A normal map built from the same plaster and paint relief keeps the
//! surface from looking smooth.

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

/// Muted paint: brick red, bone white, slate navy.
const RED: Vec3 = Vec3::new(0.61, 0.23, 0.2);
const WHITE: Vec3 = Vec3::new(0.85, 0.82, 0.76);
const NAVY: Vec3 = Vec3::new(0.18, 0.23, 0.32);
/// The tag's fill, outline and the second tag's colour.
const OCHRE: Vec3 = Vec3::new(0.76, 0.6, 0.26);
const OUTLINE: Vec3 = Vec3::new(0.14, 0.14, 0.15);
const TEAL: Vec3 = Vec3::new(0.3, 0.49, 0.47);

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
            let mut painted = false;
            if let Some(paint) = flag.colour(p, s) {
                // Worn patches let the plaster through, most at the edges.
                let wear = fbm(p * 6.5 + s * 2.1, 3) - 0.22 * flag.edge(p);
                if wear > 0.27 {
                    colour = paint * (0.9 + 0.12 * fine);
                    relief += 0.05;
                    painted = true;
                }
            }
            if let Some(drip) = flag.drip(p, s) {
                colour = drip;
                relief += 0.04;
                painted = true;
            }
            if let Some(dot) = splatter(p, size, s) {
                colour = dot;
                relief += 0.03;
                painted = true;
            }
            if let Some(tag) = tags(p, size) {
                colour = tag;
                relief += 0.05;
                painted = true;
            }
            art.colour.push(colour);
            art.relief.push(relief * 2.5);
            art.painted.push(painted);
        }
    }
    art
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
        let w = size.x * 0.84;
        let h = (w / 1.9).min(size.y * 0.62);
        Self {
            left: (size.x - w) / 2.,
            top: size.y * 0.1,
            w,
            h,
        }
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

    /// How close `p` is to the flag's edge: 1 on it, 0 a fifth in.
    fn edge(&self, p: Vec2) -> f32 {
        let u = ((p.x - self.left) / self.w).clamp(0., 1.);
        let v = ((p.y - self.top) / self.h).clamp(0., 1.);
        let d = u.min(1. - u).min(v.min(1. - v));
        (1. - d * 5.).clamp(0., 1.)
    }

    /// The paint at `p`, before wear, if `p` lies on the flag.
    fn colour(&self, p: Vec2, s: f32) -> Option<Vec3> {
        let (u, v, light) = self.local(p, s);
        // A ragged, brushed boundary rather than a ruled one.
        let rag = 0.012 * (fbm(p * 9. + s, 2) - 0.5);
        if !(rag..1. - rag).contains(&u) || !(rag..1. - rag).contains(&v) {
            return None;
        }
        let shade = 1. + 0.16 * light;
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
        let start = self.top + self.h + dy - 0.03;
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

/// A fleck of thrown paint near the flag's ends, if one covers `p`.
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
    let colours = [RED, WHITE, NAVY, OCHRE, TEAL];
    Some(colours[(hash(k + 4.9) * colours.len() as f32) as usize % colours.len()])
}

/// The tags: "FIRST CONTACT" big along the bottom in outlined ochre, and a
/// small teal "FC" in the top right corner.
fn tags(p: Vec2, size: Vec2) -> Option<Vec3> {
    let big = (size.x * 0.8 / (13. * 6.)).min(size.y * 0.13 / 7.);
    let bottom = Vec2::new(size.x / 2., size.y * 0.9);
    let small = big * 0.45;
    let corner = Vec2::new(size.x * 0.88, size.y * 0.06);
    lettering(p, "FIRST CONTACT", bottom, big, OCHRE)
        .or_else(|| lettering(p, "FC", corner, small, TEAL))
}

/// `text` in the sign font centred on `centre`, each font pixel `cell`
/// metres, leaning forward like a sprayed tag, with a dark outline.
fn lettering(p: Vec2, text: &str, centre: Vec2, cell: f32, fill: Vec3) -> Option<Vec3> {
    let advance = 6.;
    let width = text.len() as f32 * advance - 1.;
    // Font pixels from the text's top-left, sheared so letters lean right.
    let local = (p - centre) / cell + Vec2::new(width / 2., 3.5);
    let fx = local.x + (local.y - 3.5) * 0.22;
    let fy = local.y;
    let ink = |x: f32, y: f32| -> bool {
        if x < 0. || !(0. ..7.).contains(&y) {
            return false;
        }
        let (i, gx) = ((x / advance) as usize, x % advance);
        let Some(&c) = text.as_bytes().get(i) else {
            return false;
        };
        gx < 5. && super::sign::glyph(c)[y as usize] >> (4 - gx as u32) & 1 == 1
    };
    if ink(fx, fy) {
        return Some(fill);
    }
    // Anything within a third of a font pixel of ink is outline.
    let o = 0.34;
    [
        (-o, 0.),
        (o, 0.),
        (0., -o),
        (0., o),
        (o, o),
        (-o, -o),
        (o, -o),
        (-o, o),
    ]
    .iter()
    .any(|&(dx, dy)| ink(fx + dx, fy + dy))
    .then_some(OUTLINE)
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

    fn mural() -> Art {
        paint(Vec2::new(4.5, 5.5), 0x8f4a35, 3)
    }

    #[test]
    fn the_flag_shows_stripes_and_a_starred_canton_in_muted_paint() {
        let art = mural();
        let flag = FlagArea::new(Vec2::new(4.5, 5.5), 3. * 17.31);
        let sample = |u: f32, v: f32| {
            flag.colour(
                Vec2::new(flag.left + u * flag.w, flag.top + v * flag.h),
                3. * 17.31,
            )
        };
        // Top-left is the navy canton; across the top to the right a red
        // stripe, then white below it.
        let canton = sample(0.03, 0.03).unwrap() / 1.16;
        assert!(canton.z > canton.x, "{canton}");
        // Somewhere in the canton there are white stars.
        let stars = (0..400)
            .filter(|i| {
                let c = sample(0.4 * (*i % 20) as f32 / 20., 0.5 * (*i / 20) as f32 / 20.);
                c.is_some_and(|c| c.x > 0.6)
            })
            .count();
        assert!(stars > 20, "{stars}");
        // Muted: no channel of any paint goes near full strength.
        for c in [RED, WHITE, NAVY, OCHRE, TEAL] {
            assert!(c.max_element() < 0.9 && c.min_element() > 0.1, "{c}");
        }
        // The flag and tag cover a good part of the wall.
        assert!(art.painted.iter().filter(|p| **p).count() > art.painted.len() / 5);
    }

    #[test]
    fn worn_paint_lets_the_plaster_show_through() {
        let art = mural();
        // Inside the flag, some texels are still bare plaster.
        let (x0, x1) = (0.15, 0.85);
        let (y0, y1) = (0.15, 0.4);
        let mut bare = 0;
        let mut total = 0;
        for i in 0..40 {
            for j in 0..20 {
                let k = at(
                    &art,
                    x0 + (x1 - x0) * i as f32 / 40.,
                    y0 + (y1 - y0) * j as f32 / 20.,
                );
                total += 1;
                bare += usize::from(!art.painted[k]);
            }
        }
        assert!(bare > total / 50 && bare < total / 2, "{bare} of {total}");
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
    fn the_tag_spells_first_contact_along_the_bottom() {
        let size = Vec2::new(4.5, 5.5);
        let big = (size.x * 0.8 / 78.).min(size.y * 0.13 / 7.);
        let centre = Vec2::new(size.x / 2., size.y * 0.9);
        let left = centre.x - (13. * 6. - 1.) / 2. * big;
        // The F's top bar: ink across its top row, outline just above.
        let top = centre.y - 3.5 * big;
        let fill = tags(
            Vec2::new(left + 2.5 * big + 0.77 * big, top + 0.5 * big),
            size,
        );
        assert_eq!(fill, Some(OCHRE));
        assert_eq!(
            tags(
                Vec2::new(left + 2.5 * big + 0.77 * big, top - 0.2 * big),
                size
            ),
            Some(OUTLINE)
        );
        // Clear plaster well above the tag.
        assert_eq!(tags(Vec2::new(centre.x, top - 3. * big), size), None);
    }

    #[test]
    fn unpainted_plaster_keeps_the_walls_colour() {
        let art = mural();
        let base = srgb_hex(0x8f4a35);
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
