//! Minimap chart (#104, #137): sorts a map's geometry into ground, low
//! cover, trees and structures on a north-up grid. World -Z points up the
//! grid and +X to the right. The client draws the chart; `fc-map-convert`
//! bakes it into `MapFile::minimap`, because converted GR1 maps keep their
//! geometry in a collision trimesh rather than in box solids.

use super::foliage_concealment_height;
use super::maps::{
    CollisionMesh, MAX_COORD, MAX_MINIMAP_SIDE, MapFile, MinimapData, SolidData, TerrainMesh,
};
use bevy::math::{Quat, UVec2, Vec2, Vec3, Vec3Swizzles, vec2, vec3};
use bevy::transform::components::Transform;

/// Longest side of a chart baked by the converter.
pub const BAKE_RES: u32 = 512;

/// Later layers draw over earlier ones.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Layer {
    Ground,
    Low,
    Tree,
    Structure,
}

/// Footprints above this many square metres are terrain masses (hills,
/// cliffs) rather than buildings, so they draw in the low tone.
const TERRAIN_AREA: f32 = 1_500.;
/// A trimesh face closer to vertical than this (|normal.y|) is a wall.
const WALL: f32 = 0.2;
/// A trimesh face steeper than this (|normal.y|) is a bank or rock face.
const SLOPE: f32 = 0.8;

pub fn layer(name: &str, bottom: f32, height: f32, area: f32) -> Layer {
    match name {
        "ground" | "asphalt" => Layer::Ground,
        "trunk" => Layer::Tree,
        _ if area > TERRAIN_AREA => Layer::Low,
        _ if height >= 1.5 || bottom + height >= 2. => Layer::Structure,
        _ if height < 0.3 && bottom < 0.5 => Layer::Ground,
        _ => Layer::Low,
    }
}

/// Footprint of a box on the ground plane: the convex hull of its corners
/// projected onto `(x, z)`, plus its vertical bounds.
pub fn footprint(pose: &Transform, size: Vec3) -> (Vec<Vec2>, f32, f32) {
    let half = size * 0.5;
    let mut corners = Vec::with_capacity(8);
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    for i in 0..8 {
        let local = vec3(
            if i & 1 == 0 { -half.x } else { half.x },
            if i & 2 == 0 { -half.y } else { half.y },
            if i & 4 == 0 { -half.z } else { half.z },
        );
        let p = pose.transform_point(local);
        low = low.min(p.y);
        high = high.max(p.y);
        corners.push(p.xz());
    }
    (hull(corners), low, high - low)
}

pub fn hull(mut points: Vec<Vec2>) -> Vec<Vec2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let cross = |o: Vec2, a: Vec2, b: Vec2| (a - o).perp_dot(b - o);
    let mut out: Vec<Vec2> = Vec::with_capacity(points.len() * 2);
    for pass in [
        &points[..],
        &points.iter().rev().copied().collect::<Vec<_>>()[..],
    ] {
        let start = out.len();
        for &p in pass {
            while out.len() >= start + 2 && cross(out[out.len() - 2], out[out.len() - 1], p) <= 0. {
                out.pop();
            }
            out.push(p);
        }
        out.pop();
    }
    out
}

pub fn area(polygon: &[Vec2]) -> f32 {
    let edges = polygon.iter().zip(polygon.iter().cycle().skip(1));
    edges.map(|(a, b)| a.perp_dot(*b)).sum::<f32>().abs() * 0.5
}

/// Whether `p` lies inside the counter-clockwise polygon or within `grow`
/// of its edge, so walls thinner than a texel still show up.
pub fn covers(polygon: &[Vec2], p: Vec2, grow: f32) -> bool {
    let mut edges = polygon.iter().zip(polygon.iter().cycle().skip(1));
    let inside = polygon.len() >= 3 && edges.clone().all(|(&a, &b)| (b - a).perp_dot(p - a) >= 0.);
    inside
        || edges.any(|(&a, &b)| {
            let along = b - a;
            let t = ((p - a).dot(along) / along.length_squared().max(1e-6)).clamp(0., 1.);
            p.distance(a + along * t) <= grow
        })
}

pub struct Shape {
    pub layer: Layer,
    pub polygon: Vec<Vec2>,
}

impl Shape {
    pub fn solid(name: &str, pose: &Transform, size: Vec3) -> Self {
        let (polygon, bottom, height) = footprint(pose, size);
        Self {
            layer: layer(name, bottom, height, area(&polygon)),
            polygon,
        }
    }

    /// A tree crown, or `None` for foliage too low to chart.
    pub fn tree(name: &str, pose: &Transform) -> Option<Self> {
        if foliage_concealment_height(name) < 4. {
            return None;
        }
        let radius = 1.6 * pose.scale.x.abs().max(pose.scale.z.abs());
        let polygon = (0..8)
            .map(|i| {
                let angle = i as f32 * std::f32::consts::TAU / 8.;
                pose.translation.xz() + Vec2::from_angle(angle) * radius
            })
            .collect();
        Some(Self {
            layer: Layer::Tree,
            polygon,
        })
    }
}

/// The ground shapes' extent, or every shape's when there is no ground.
pub fn bounds(shapes: &[Shape]) -> Option<(Vec2, Vec2)> {
    let ground = shapes.iter().any(|s| s.layer == Layer::Ground);
    let points = shapes
        .iter()
        .filter(|s| !ground || s.layer == Layer::Ground)
        .flat_map(|s| s.polygon.iter().copied());
    let (min, max) = points.fold((Vec2::MAX, Vec2::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
    (min.x < max.x && min.y < max.y).then_some((min, max))
}

/// An invisible barrier at least this tall, at most this thick and at least
/// this long is part of a map's perimeter fence (#869).
const FENCE_HEIGHT: f32 = 20.;
const FENCE_DEPTH: f32 = 3.;
const FENCE_LENGTH: f32 = 30.;

/// The ground-plane box of a collision-only solid when it is a perimeter
/// barrier: a tall, thin, long wall that closes one side of the play area.
pub fn barrier(pose: &Transform, size: Vec3) -> Option<(Vec2, Vec2)> {
    let (polygon, _, height) = footprint(pose, size);
    let (lo, hi) = polygon.iter().fold((Vec2::MAX, Vec2::MIN), |(lo, hi), &p| {
        (lo.min(p), hi.max(p))
    });
    let extent = hi - lo;
    (height >= FENCE_HEIGHT
        && extent.min_element() <= FENCE_DEPTH
        && extent.max_element() >= FENCE_LENGTH)
        .then_some((lo, hi))
}

/// The play area that perimeter barriers close on all four sides (#869):
/// the rectangle between their inner faces, or `None` when the map has no
/// such fence. Terrain maps stretch their dunes and hills past it, so the
/// fence, not the terrain or the buildings, is where the map ends.
pub fn fence(barriers: impl IntoIterator<Item = (Vec2, Vec2)>) -> Option<(Vec2, Vec2)> {
    let barriers: Vec<_> = barriers.into_iter().collect();
    let (lo, hi) = barriers
        .iter()
        .fold((Vec2::MAX, Vec2::MIN), |(a, b), &(lo, hi)| {
            (a.min(lo), b.max(hi))
        });
    let mid = (lo + hi) / 2.;
    // West and north walls give their far faces, east and south their near.
    let (mut min, mut max) = (Vec2::MIN, Vec2::MAX);
    for (lo, hi) in barriers {
        let centre = (lo + hi) / 2.;
        // A wall runs along its longer side and closes the other axis.
        let axis = if hi.x - lo.x < hi.y - lo.y { 0 } else { 1 };
        if centre[axis] < mid[axis] {
            min[axis] = min[axis].max(hi[axis]);
        } else {
            max[axis] = max[axis].min(lo[axis]);
        }
    }
    (min.cmpgt(Vec2::MIN).all() && max.cmplt(Vec2::MAX).all() && min.cmplt(max).all())
        .then_some((min, max))
}

/// One collision face. `built` marks wood, metal or glass.
pub struct Face {
    pub corners: [Vec3; 3],
    pub built: bool,
}

pub fn mesh_faces(mesh: &CollisionMesh) -> Vec<Face> {
    let vertex = |i: u32| mesh.vertices.get(i as usize).copied().map(Vec3::from_array);
    mesh.indices
        .iter()
        .enumerate()
        .filter_map(|(i, tri)| {
            let corners = [vertex(tri[0])?, vertex(tri[1])?, vertex(tri[2])?];
            let material = mesh
                .tri_materials
                .get(i)
                .and_then(|&m| mesh.materials.get(m as usize));
            let built = material.is_some_and(|m| matches!(m.as_str(), "wood" | "metal" | "glass"));
            Some(Face { corners, built })
        })
        .collect()
}

pub fn terrain_faces(terrain: &TerrainMesh) -> Vec<Face> {
    let (cols, rows) = (terrain.cols, terrain.rows);
    if cols < 2 || rows < 2 || terrain.heights.len() != cols * rows {
        return Vec::new();
    }
    let point = |x: usize, z: usize| {
        vec3(
            terrain.origin[0] + x as f32 * terrain.cell_size,
            terrain.heights[z * cols + x],
            terrain.origin[1] + z as f32 * terrain.cell_size,
        )
    };
    let mut faces = Vec::with_capacity((cols - 1) * (rows - 1) * 2);
    for z in 0..rows - 1 {
        for x in 0..cols - 1 {
            let (a, b, c, d) = (
                point(x, z),
                point(x + 1, z),
                point(x, z + 1),
                point(x + 1, z + 1),
            );
            faces.push(Face {
                corners: [a, c, b],
                built: false,
            });
            faces.push(Face {
                corners: [b, c, d],
                built: false,
            });
        }
    }
    faces
}

/// What the faces over one cell say about it.
#[derive(Clone, Copy)]
struct Relief {
    low: f32,
    high: f32,
    wall: f32,
    slope: bool,
    built: bool,
}

impl Default for Relief {
    fn default() -> Self {
        Self {
            low: f32::MAX,
            high: f32::MIN,
            wall: 0.,
            slope: false,
            built: false,
        }
    }
}

impl Relief {
    fn layer(&self) -> Option<Layer> {
        if self.low > self.high {
            return None;
        }
        let rise = self.high - self.low;
        Some(if self.built || self.wall >= 1.5 || rise >= 2. {
            Layer::Structure
        } else if self.slope || self.wall >= 0.4 || rise >= 0.5 {
            Layer::Low
        } else {
            Layer::Ground
        })
    }
}

/// A north-up grid of layers covering the world rectangle `min..min + span`.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub min: Vec2,
    pub span: Vec2,
    pub size: UVec2,
    pub cells: Vec<Option<Layer>>,
}

impl Grid {
    /// An empty grid whose longer side has `res` cells.
    pub fn new(min: Vec2, span: Vec2, res: u32) -> Self {
        let texel = span.max_element() / res as f32;
        let size = (span / texel).ceil().as_uvec2().max(UVec2::ONE);
        Self {
            min,
            span,
            size,
            cells: vec![None; (size.x * size.y) as usize],
        }
    }

    fn texel(&self) -> f32 {
        self.span.max_element() / self.size.max_element() as f32
    }

    fn centre(&self, x: u32, y: u32) -> Vec2 {
        self.min + (vec2(x as f32, y as f32) + 0.5) * self.texel()
    }

    /// The cells whose centres may lie within `grow` of the box `lo..hi`.
    fn reach(&self, lo: Vec2, hi: Vec2, grow: f32) -> (UVec2, UVec2) {
        let texel = self.texel();
        let first = ((lo - grow - self.min) / texel)
            .floor()
            .max(Vec2::ZERO)
            .as_uvec2();
        let last = ((hi + grow - self.min) / texel)
            .ceil()
            .max(Vec2::ZERO)
            .as_uvec2()
            .min(self.size);
        (first, last)
    }

    fn mark(&mut self, x: u32, y: u32, layer: Layer) {
        let cell = &mut self.cells[(y * self.size.x + x) as usize];
        *cell = (*cell).max(Some(layer));
    }

    pub fn get(&self, x: i64, y: i64) -> Option<Layer> {
        (x >= 0 && y >= 0 && x < self.size.x as i64 && y < self.size.y as i64)
            .then(|| self.cells[(y as u32 * self.size.x + x as u32) as usize])
            .flatten()
    }

    /// The layer under a world point.
    pub fn at(&self, world: Vec2) -> Option<Layer> {
        let cell = ((world - self.min) / self.texel()).floor();
        self.get(cell.x as i64, cell.y as i64)
    }

    pub fn draw_shapes(&mut self, shapes: &[Shape]) {
        let texel = self.texel();
        for shape in shapes {
            let grow = if shape.layer == Layer::Tree {
                texel
            } else {
                texel * 0.5
            };
            let (lo, hi) = shape
                .polygon
                .iter()
                .fold((Vec2::MAX, Vec2::MIN), |(lo, hi), &p| {
                    (lo.min(p), hi.max(p))
                });
            let (first, last) = self.reach(lo, hi, grow);
            for y in first.y..last.y {
                for x in first.x..last.x {
                    if covers(&shape.polygon, self.centre(x, y), grow) {
                        self.mark(x, y, shape.layer);
                    }
                }
            }
        }
    }

    /// Chart collision faces by the relief they give each cell: tall walls
    /// and stacked floors are structures, banks and rocks low cover, and
    /// the rest ground.
    pub fn draw_faces(&mut self, faces: &[Face]) {
        let grow = self.texel() * 0.5;
        let mut relief = vec![Relief::default(); self.cells.len()];
        for face in faces {
            let [a, b, c] = face.corners;
            let normal = (b - a).cross(c - a);
            let length = normal.length();
            if length.is_nan() || length <= 1e-6 {
                continue;
            }
            let up = normal.y.abs() / length;
            let low = a.y.min(b.y).min(c.y);
            let high = a.y.max(b.y).max(c.y);
            let mut flat = vec![a.xz(), b.xz(), c.xz()];
            if (flat[1] - flat[0]).perp_dot(flat[2] - flat[0]) < 0. {
                flat.swap(1, 2);
            }
            let lo = flat[0].min(flat[1]).min(flat[2]);
            let hi = flat[0].max(flat[1]).max(flat[2]);
            let (first, last) = self.reach(lo, hi, grow);
            for y in first.y..last.y {
                for x in first.x..last.x {
                    let p = self.centre(x, y);
                    if !covers(&flat, p, grow) {
                        continue;
                    }
                    let cell = &mut relief[(y * self.size.x + x) as usize];
                    cell.built |= face.built;
                    if up < WALL {
                        cell.wall = cell.wall.max(high - low);
                        cell.low = cell.low.min(low);
                        cell.high = cell.high.max(high);
                    } else {
                        let along = vec3(p.x, 0., p.y) - a;
                        let height = (a.y - (normal.x * along.x + normal.z * along.z) / normal.y)
                            .clamp(low, high);
                        cell.low = cell.low.min(height);
                        cell.high = cell.high.max(height);
                        cell.slope |= up < SLOPE;
                    }
                }
            }
        }
        for (i, cell) in relief.iter().enumerate() {
            if let Some(layer) = cell.layer() {
                let i = i as u32;
                self.mark(i % self.size.x, i / self.size.x, layer);
            }
        }
    }

    /// The same chart with `res` cells along its longer side. A coarser
    /// cell keeps the top layer of the cells it covers, so thin walls stay.
    pub fn resample(&self, res: u32) -> Self {
        let mut out = Self::new(self.min, self.span, res);
        let (texel, step) = (out.texel(), self.texel());
        for y in 0..out.size.y {
            for x in 0..out.size.x {
                let lo = out.min + vec2(x as f32, y as f32) * texel;
                let first = ((lo - self.min) / step + 1e-3).floor().as_ivec2();
                let last = ((lo + texel - self.min) / step - 1e-3)
                    .floor()
                    .as_ivec2()
                    .max(first);
                let mut top = None;
                for sy in first.y..=last.y {
                    for sx in first.x..=last.x {
                        top = top.max(self.get(sx as i64, sy as i64));
                    }
                }
                out.cells[(y * out.size.x + x) as usize] = top;
            }
        }
        out
    }
}

/// Pad an extent by 2 % so outlines stay inside the chart.
/// Margin a chart adds on each side, as a share of the map's longer side.
pub const PAD: f32 = 0.02;

pub fn padded(min: Vec2, max: Vec2) -> (Vec2, Vec2) {
    let pad = (max - min).max_element() * PAD;
    (min - pad, max - min + 2. * pad)
}

/// Chart a map file. `extra` adds solids that guide the chart without
/// being in the file, such as the GR1 slabs a trimesh export replaces.
pub fn chart(file: &MapFile, extra: &[SolidData], res: u32) -> Option<Grid> {
    let mut faces = file
        .collision_mesh
        .as_ref()
        .map(mesh_faces)
        .unwrap_or_default();
    faces.extend(file.terrain.as_ref().map(terrain_faces).unwrap_or_default());
    let meshed = !faces.is_empty();
    let mut shapes: Vec<Shape> = file
        .solids
        .iter()
        .chain(extra)
        // With a trimesh the ground comes from its faces; ground boxes are
        // the oversized safety floor and the slabs it replaced.
        .filter(|s| !(meshed && s.name == "ground"))
        .map(|s| {
            let pose = Transform::from_translation(Vec3::from_array(s.pos))
                .with_rotation(Quat::from_array(s.rot));
            Shape::solid(&s.name, &pose, Vec3::from_array(s.size))
        })
        .collect();
    shapes.extend(file.scenery.iter().filter_map(|p| {
        let pose = Transform::from_translation(Vec3::from_array(p.pos))
            .with_rotation(Quat::from_array(p.rot))
            .with_scale(Vec3::from_array(p.scale));
        Shape::tree(&p.name, &pose)
    }));
    let (min, max) = if meshed {
        let corners = faces.iter().flat_map(|f| f.corners.map(|c| c.xz()));
        let shape_points = shapes.iter().flat_map(|s| s.polygon.iter().copied());
        let (min, max) = corners
            .chain(shape_points)
            .fold((Vec2::MAX, Vec2::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
        (min.x < max.x && min.y < max.y).then_some((min, max))?
    } else {
        bounds(&shapes)?
    };
    let (min, span) = padded(min, max);
    let mut grid = Grid::new(min, span, res);
    grid.draw_faces(&faces);
    grid.draw_shapes(&shapes);
    Some(grid)
}

/// Bake a map file's chart for `MapFile::minimap`.
pub fn bake(file: &MapFile, extra: &[SolidData]) -> Option<MinimapData> {
    chart(file, extra, BAKE_RES).map(|grid| MinimapData::encode(&grid))
}

fn code(cell: Option<Layer>) -> char {
    match cell {
        None => '.',
        Some(Layer::Ground) => 'g',
        Some(Layer::Low) => 'l',
        Some(Layer::Tree) => 't',
        Some(Layer::Structure) => 's',
    }
}

fn cell(code: char) -> Option<Option<Layer>> {
    Some(match code {
        '.' => None,
        'g' => Some(Layer::Ground),
        'l' => Some(Layer::Low),
        't' => Some(Layer::Tree),
        's' => Some(Layer::Structure),
        _ => return None,
    })
}

impl MinimapData {
    pub fn encode(grid: &Grid) -> Self {
        let mut cells = String::new();
        let mut run = grid.cells.iter().peekable();
        while let Some(&first) = run.next() {
            let mut count = 1;
            while run.next_if(|&&next| next == first).is_some() {
                count += 1;
            }
            if count > 1 {
                cells.push_str(&count.to_string());
            }
            cells.push(code(first));
        }
        Self {
            min: grid.min.to_array(),
            span: grid.span.to_array(),
            cols: grid.size.x,
            rows: grid.size.y,
            cells,
        }
    }

    /// The grid, after checking every bound a hostile map could abuse.
    pub fn decode(&self) -> Result<Grid, String> {
        if !(1..=MAX_MINIMAP_SIDE).contains(&self.cols)
            || !(1..=MAX_MINIMAP_SIDE).contains(&self.rows)
        {
            return Err(format!(
                "grid {}x{} outside 1..={MAX_MINIMAP_SIDE}",
                self.cols, self.rows
            ));
        }
        if !self
            .min
            .iter()
            .all(|v| v.is_finite() && v.abs() <= MAX_COORD)
            || !self
                .span
                .iter()
                .all(|v| v.is_finite() && *v > 0. && *v <= 2. * MAX_COORD)
        {
            return Err("world rectangle out of range".to_owned());
        }
        let total = (self.cols * self.rows) as usize;
        let mut cells = Vec::with_capacity(total);
        let mut count: Option<usize> = None;
        for c in self.cells.chars() {
            if let Some(digit) = c.to_digit(10) {
                let next = count.unwrap_or(0) * 10 + digit as usize;
                if next > total {
                    return Err("run longer than the grid".to_owned());
                }
                count = Some(next);
                continue;
            }
            let layer = cell(c).ok_or_else(|| format!("unknown cell code {c:?}"))?;
            let run = count.take().unwrap_or(1);
            if run == 0 || cells.len() + run > total {
                return Err("cell runs do not fill the grid".to_owned());
            }
            cells.extend(std::iter::repeat_n(layer, run));
        }
        if count.is_some() || cells.len() != total {
            return Err("cell runs do not fill the grid".to_owned());
        }
        Ok(Grid {
            min: Vec2::from_array(self.min),
            span: Vec2::from_array(self.span),
            size: UVec2::new(self.cols, self.rows),
            cells,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::maps::SceneryData;

    fn face(corners: [[f32; 3]; 3]) -> Face {
        Face {
            corners: corners.map(Vec3::from_array),
            built: false,
        }
    }

    /// A 40 m square yard: a floor, a 3 m wall along x = 10 and a bank
    /// rising 6 m over the 4 m strip at the west edge.
    fn yard() -> Vec<Face> {
        let mut faces = vec![
            face([[-16., 0., -20.], [-16., 0., 20.], [20., 0., -20.]]),
            face([[20., 0., -20.], [-16., 0., 20.], [20., 0., 20.]]),
        ];
        faces.push(face([[10., 0., -5.], [10., 3., -5.], [10., 0., 5.]]));
        faces.push(face([[10., 3., -5.], [10., 3., 5.], [10., 0., 5.]]));
        faces.push(face([[-20., 6., -20.], [-20., 6., 20.], [-16., 0., -20.]]));
        faces.push(face([[-16., 0., -20.], [-20., 6., 20.], [-16., 0., 20.]]));
        faces
    }

    #[test]
    fn trimesh_faces_chart_as_ground_wall_and_bank() {
        let mut grid = Grid::new(vec2(-20., -20.), vec2(40., 40.), 80);
        grid.draw_faces(&yard());
        assert_eq!(grid.at(vec2(0., 0.)), Some(Layer::Ground), "flat floor");
        assert_eq!(grid.at(vec2(10., 0.)), Some(Layer::Structure), "3 m wall");
        assert_eq!(
            grid.at(vec2(10., 12.)),
            Some(Layer::Ground),
            "past the wall's end"
        );
        assert_eq!(grid.at(vec2(-18., 0.)), Some(Layer::Low), "steep bank");
    }

    #[test]
    fn built_materials_chart_as_structures() {
        let mut grid = Grid::new(vec2(-5., -5.), vec2(10., 10.), 20);
        let mut deck = face([[-2., 0.5, -2.], [-2., 0.5, 2.], [2., 0.5, -2.]]);
        deck.built = true;
        grid.draw_faces(&[deck]);
        assert_eq!(grid.at(vec2(-1., -1.)), Some(Layer::Structure));
        assert_eq!(grid.at(vec2(3., 3.)), None);
    }

    fn file(solids: Vec<SolidData>, mesh: Option<CollisionMesh>) -> MapFile {
        MapFile {
            solids,
            collision_mesh: mesh,
            scenery: vec![SceneryData {
                name: "fir".into(),
                pos: [5., 0., 5.],
                rot: [0., 0., 0., 1.],
                scale: [1., 1., 1.],
            }],
            ..MapFile::default()
        }
    }

    fn safety_floor() -> SolidData {
        SolidData {
            name: "ground".into(),
            pos: [0., -0.25, 0.],
            rot: [0., 0., 0., 1.],
            size: [400., 0.5, 400.],
            color: 0,
            collision_only: true,
            material: None,
        }
    }

    fn yard_mesh() -> CollisionMesh {
        let faces = yard();
        CollisionMesh {
            vertices: faces
                .iter()
                .flat_map(|f| f.corners.map(|c| c.to_array()))
                .collect(),
            indices: (0..faces.len() as u32)
                .map(|i| [3 * i, 3 * i + 1, 3 * i + 2])
                .collect(),
            materials: Vec::new(),
            tri_materials: Vec::new(),
        }
    }

    #[test]
    fn a_trimesh_map_is_bounded_by_its_mesh_not_the_safety_floor() {
        let grid = chart(&file(vec![safety_floor()], Some(yard_mesh())), &[], 128).unwrap();
        assert!(grid.span.max_element() < 50., "span {}", grid.span);
        assert_eq!(grid.at(vec2(10., 0.)), Some(Layer::Structure));
        assert_eq!(
            grid.at(vec2(5., 5.)),
            Some(Layer::Tree),
            "scenery trees still chart"
        );
    }

    #[test]
    fn extra_slabs_add_structures_the_trimesh_lacks() {
        let hut = SolidData {
            name: "wood".into(),
            pos: [0., 1.5, 10.],
            rot: [0., 0., 0., 1.],
            size: [4., 3., 4.],
            color: 0,
            collision_only: false,
            material: None,
        };
        let map = file(vec![safety_floor()], Some(yard_mesh()));
        assert_eq!(
            chart(&map, &[], 128).unwrap().at(vec2(0., 10.)),
            Some(Layer::Ground)
        );
        let with = chart(&map, &[hut, safety_floor()], 128).unwrap();
        assert_eq!(with.at(vec2(0., 10.)), Some(Layer::Structure));
        assert!(
            with.span.max_element() < 50.,
            "slab ground boxes do not widen it"
        );
    }

    #[test]
    fn baked_charts_round_trip_and_reject_bad_runs() {
        let grid = chart(&file(vec![safety_floor()], Some(yard_mesh())), &[], 96).unwrap();
        let baked = MinimapData::encode(&grid);
        assert!(
            baked.cells.len() < grid.cells.len(),
            "runs compress the grid"
        );
        assert_eq!(baked.decode().unwrap(), grid);
        let broken = |cells: &str, cols: u32| {
            MinimapData {
                cols,
                rows: 2,
                cells: cells.into(),
                ..baked.clone()
            }
            .decode()
        };
        assert!(broken("2g2s", 2).is_ok());
        assert!(broken("2g1s", 2).is_err(), "too few cells");
        assert!(broken("2g3s", 2).is_err(), "too many cells");
        assert!(broken("4x", 2).is_err(), "unknown code");
        assert!(broken("4g7", 2).is_err(), "dangling count");
        assert!(broken("99999999999g", 2).is_err(), "huge run");
        assert!(broken("4g", 0).is_err(), "empty grid");
        assert!(broken("2050g", 1025).is_err(), "grid too wide");
    }

    #[test]
    fn a_fence_needs_tall_thin_walls_on_all_four_sides() {
        let wall =
            |x: f32, z: f32, size: Vec3| barrier(&Transform::from_xyz(x, size.y / 2., z), size);
        let side = |x: f32, z: f32| {
            let size = if x != 0. {
                vec3(1., 40., 82.)
            } else {
                vec3(82., 40., 1.)
            };
            wall(x, z, size).expect("a perimeter wall")
        };
        assert_eq!(wall(0., 0., vec3(1., 8., 82.)), None, "too low");
        assert_eq!(wall(0., 0., vec3(6., 40., 82.)), None, "a building");
        assert_eq!(wall(0., 0., vec3(1., 40., 10.)), None, "a pillar");
        let walls = [
            side(-40.5, 0.),
            side(40.5, 0.),
            side(0., -30.5),
            side(0., 30.5),
        ];
        assert_eq!(
            fence(walls),
            Some((vec2(-40., -30.), vec2(40., 30.))),
            "inner faces"
        );
        assert_eq!(fence(walls.into_iter().take(3)), None, "one side open");
    }

    #[test]
    fn resampling_keeps_features_in_place_and_thin_walls_when_shrinking() {
        let mut grid = Grid::new(vec2(-20., -20.), vec2(40., 40.), 80);
        grid.draw_faces(&yard());
        for res in [20, 40, 160] {
            let other = grid.resample(res);
            assert_eq!(other.size.max_element(), res);
            for p in [vec2(0., 0.), vec2(10.2, 0.), vec2(-18.5, 0.)] {
                assert_eq!(other.at(p), grid.at(p), "{p} at {res}");
            }
        }
    }
}
