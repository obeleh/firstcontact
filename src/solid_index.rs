//! A uniform grid over a map's box solids (#158).
//!
//! Ray casts and body overlaps used to test every solid on the map. The grid
//! buckets each solid's world bounding box into square XZ columns once, so a
//! query tests only the solids in the columns it crosses. Height is not
//! bucketed: maps are wide rather than tall, and downward probes then visit
//! one column.
//!
//! The grid only narrows the candidates. Queries run the same per-solid tests
//! as the exhaustive scan, in an order that yields the same answer (see
//! [`super::Range::ray_solids_indexed`] and [`super::Range::blocker`]).

use super::Solid;
use bevy::math::{Mat3, Vec2, Vec3, Vec3Swizzles};
use std::sync::{Arc, RwLock};

/// Solids that move during play. They stay out of the grid and every query tests them.
const MOVING: &[&str] = &["moving plate", super::doors::NAME, super::glass::NAME];
/// Whether a solid moves during play.
fn moves(s: &Solid) -> bool {
    MOVING.contains(&s.name)
}
/// Slack added to every bounding box, so rounding never leaves a hit point
/// just outside the columns that list its solid.
const PAD: f32 = 0.01;
/// A solid spanning more columns than this (a ground slab, a map-wide wall)
/// goes on the always-tested list instead.
const WIDE: usize = 256;
/// The most columns a grid may have.
const MAX_CELLS: usize = 1 << 20;

/// Solids tested by indexed and full queries, counted only in test-support
/// builds so the benchmark can report how many each query touched.
#[cfg(feature = "test-support")]
pub static TESTED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[inline]
pub fn tested() {
    #[cfg(feature = "test-support")]
    TESTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// The world-space half extents of a solid's box.
pub fn extent(s: &Solid) -> Vec3 {
    Mat3::from_quat(s.pose.rotation).abs() * (s.size * 0.5)
}

pub struct Grid {
    /// How many solids the grid was built from. A different count means the
    /// list changed and the grid is rebuilt.
    len: usize,
    min: Vec2,
    cell: f32,
    cols: usize,
    rows: usize,
    /// Column `c`'s solids are `items[starts[c]..starts[c + 1]]`, ascending.
    starts: Vec<u32>,
    items: Vec<u32>,
    /// Moving and very wide solids, ascending; every query tests them.
    always: Vec<u32>,
}

impl Grid {
    pub fn build(solids: &[Solid], moving: &[u32]) -> Self {
        let mut boxes = Vec::with_capacity(solids.len());
        let mut always = Vec::new();
        let (mut lo, mut hi) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
        for (i, s) in solids.iter().enumerate().filter(|(_, s)| !s.disabled) {
            let e = extent(s);
            let (min, max) = (s.pose.translation - e - PAD, s.pose.translation + e + PAD);
            if MOVING.contains(&s.name)
                || moving.contains(&(i as u32))
                || !min.is_finite()
                || !max.is_finite()
            {
                always.push(i as u32);
                continue;
            }
            lo = lo.min(min.xz());
            hi = hi.max(max.xz());
            boxes.push((i as u32, min.xz(), max.xz()));
        }
        let mut grid = Grid {
            len: solids.len(),
            min: Vec2::ZERO,
            cell: 1.,
            cols: 0,
            rows: 0,
            starts: vec![0],
            items: Vec::new(),
            always,
        };
        if boxes.is_empty() {
            return grid;
        }
        let size = (hi - lo).max(Vec2::splat(1.));
        // Aim for a few solids per column, with columns of 1 to 8 m.
        let mut cell = (size.x * size.y / boxes.len() as f32).sqrt().clamp(1., 8.);
        while (size.x / cell).ceil() * (size.y / cell).ceil() > MAX_CELLS as f32 {
            cell *= 2.;
        }
        grid.min = lo;
        grid.cell = cell;
        grid.cols = (size.x / cell).ceil() as usize + 1;
        grid.rows = (size.y / cell).ceil() as usize + 1;
        let mut counts = vec![0u32; grid.cols * grid.rows];
        let mut placed = Vec::with_capacity(boxes.len());
        for (i, min, max) in boxes {
            let (c0, r0) = grid.column(min);
            let (c1, r1) = grid.column(max);
            if (c1 - c0 + 1) * (r1 - r0 + 1) > WIDE {
                grid.always.push(i);
                continue;
            }
            for r in r0..=r1 {
                for c in c0..=c1 {
                    counts[r * grid.cols + c] += 1;
                }
            }
            placed.push((i, c0, r0, c1, r1));
        }
        grid.always.sort_unstable();
        grid.starts = Vec::with_capacity(counts.len() + 1);
        let mut total = 0;
        grid.starts.push(0);
        for n in &counts {
            total += n;
            grid.starts.push(total);
        }
        grid.items = vec![0; total as usize];
        let mut fill: Vec<u32> = grid.starts[..counts.len()].to_vec();
        // `placed` is in ascending solid order, so every column's list is too.
        for (i, c0, r0, c1, r1) in placed {
            for r in r0..=r1 {
                for c in c0..=c1 {
                    let slot = &mut fill[r * grid.cols + c];
                    grid.items[*slot as usize] = i;
                    *slot += 1;
                }
            }
        }
        grid
    }

    /// The column holding `p`, clamped to the grid.
    fn column(&self, p: Vec2) -> (usize, usize) {
        let at = ((p - self.min) / self.cell).floor();
        (
            (at.x.max(0.) as usize).min(self.cols.saturating_sub(1)),
            (at.y.max(0.) as usize).min(self.rows.saturating_sub(1)),
        )
    }

    fn items(&self, c: usize, r: usize) -> &[u32] {
        let at = r * self.cols + c;
        &self.items[self.starts[at] as usize..self.starts[at + 1] as usize]
    }

    /// Solids whose boxes may meet the XZ rectangle `min..max`, ascending and
    /// without repeats, including the always-tested ones.
    pub fn near(&self, min: Vec2, max: Vec2, out: &mut Vec<u32>) {
        out.clear();
        out.extend_from_slice(&self.always);
        if self.cols > 0 && max.x >= self.min.x && max.y >= self.min.y {
            let (c0, r0) = self.column(min);
            let (c1, r1) = self.column(max);
            for r in r0..=r1 {
                for c in c0..=c1 {
                    out.extend_from_slice(self.items(c, r));
                }
            }
        }
        out.sort_unstable();
        out.dedup();
    }

    /// Visit the solids along a ray, column by column from the origin, until
    /// the ray passes `limit` or `visit` returns a nearer limit that the next
    /// column starts beyond. Always-tested solids come first. A solid
    /// spanning several columns may be visited more than once.
    pub fn along(&self, origin: Vec3, dir: Vec3, limit: f32, mut visit: impl FnMut(u32) -> f32) {
        let mut best = limit;
        for &i in &self.always {
            best = visit(i);
        }
        if self.cols == 0 {
            return;
        }
        let (o, d) = (origin.xz(), dir.xz());
        let max = self.min + Vec2::new(self.cols as f32, self.rows as f32) * self.cell;
        // Clip the ray to the grid's rectangle.
        let (mut t0, mut t1) = (0f32, best);
        for axis in 0..2 {
            if d[axis].abs() < 1e-12 {
                if o[axis] < self.min[axis] || o[axis] > max[axis] {
                    return;
                }
            } else {
                let a = (self.min[axis] - o[axis]) / d[axis];
                let b = (max[axis] - o[axis]) / d[axis];
                t0 = t0.max(a.min(b));
                t1 = t1.min(a.max(b));
            }
        }
        if t0 > t1 + PAD {
            return;
        }
        let (mut c, mut r) = self.column(o + d * t0);
        let step = [d.x.signum() as isize, d.y.signum() as isize];
        // Ray distance to the next column edge on each axis, and between edges.
        let mut next = [f32::INFINITY; 2];
        let mut delta = [f32::INFINITY; 2];
        for axis in 0..2 {
            if d[axis].abs() >= 1e-12 {
                let index = if axis == 0 { c } else { r } as f32;
                let edge = self.min[axis] + (index + f32::from(d[axis] > 0.)) * self.cell;
                next[axis] = (edge - o[axis]) / d[axis];
                delta[axis] = self.cell / d[axis].abs();
            }
        }
        loop {
            for &i in self.items(c, r) {
                best = visit(i);
            }
            let axis = usize::from(next[1] < next[0]);
            let entered = next[axis];
            // A hit at `best` lies in a column the ray enters at or before `best`.
            if entered.is_nan() || entered > best + PAD {
                return;
            }
            next[axis] += delta[axis];
            let (at, len) = if axis == 0 {
                (&mut c, self.cols)
            } else {
                (&mut r, self.rows)
            };
            match at.checked_add_signed(step[axis]) {
                Some(n) if n < len => *at = n,
                _ => return,
            }
        }
    }

    /// How many solids the grid was built from.
    pub fn solids(&self) -> usize {
        self.len
    }
}

/// The lazily built grid for a [`super::Range`]'s solids. Building the map
/// pushes solids one by one, so the grid is built on the first query and
/// rebuilt whenever the number of solids changes. Code that moves a solid
/// must go through [`super::Range::solids_mut`], which drops the grid, or
/// be marked moving first, like a spinner's solids (#851).
#[derive(Default)]
pub struct SolidIndex(RwLock<Option<Arc<Grid>>>, Vec<u32>);

impl SolidIndex {
    pub fn grid(&self, solids: &[Solid]) -> Arc<Grid> {
        if let Some(grid) = self.0.read().ok().and_then(|g| g.clone())
            && grid.len == solids.len()
        {
            return grid;
        }
        let grid = Arc::new(Grid::build(solids, &self.1));
        if let Ok(mut slot) = self.0.write() {
            *slot = Some(grid.clone());
        }
        grid
    }

    pub fn clear(&mut self) {
        if let Ok(slot) = self.0.get_mut() {
            *slot = None;
        }
    }

    /// Whether solid `i`, `s`, moves during play.
    pub fn moves(&self, i: u32, s: &Solid) -> bool {
        moves(s) || self.1.contains(&i)
    }

    /// Keeps solid `i` out of the grid, so that every query tests it where
    /// it stands and it may move without a rebuild.
    pub fn mark_moving(&mut self, i: usize) {
        self.clear();
        if !self.1.contains(&(i as u32)) {
            self.1.push(i as u32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Level, Range};
    use super::*;
    use bevy::math::{EulerRot, Quat, vec3};

    struct Rng(u64);
    impl Rng {
        fn unit(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 40) as f32 / (1u64 << 24) as f32
        }
        fn range(&mut self, lo: f32, hi: f32) -> f32 {
            lo + (hi - lo) * self.unit()
        }
        fn pick<T: Copy>(&mut self, items: &[T]) -> T {
            items[(self.unit() * items.len() as f32) as usize % items.len()]
        }
    }

    /// Fire `n` rays and `n` body overlaps through the index and the full
    /// scan and require identical answers. Returns how many of each hit.
    fn compare(map: &Range, n: usize, seed: u64) -> (usize, usize) {
        let mut rng = Rng(seed | 1);
        let cell = map.6.grid(&map.0).cell;
        let (lo, hi) = map.0.iter().fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), s| {
                let e = extent(s).min(Vec3::splat(60.));
                (
                    lo.min(s.pose.translation - e),
                    hi.max(s.pose.translation + e),
                )
            },
        );
        let (mut rays, mut bodies) = (0, 0);
        for _ in 0..n {
            let target = &map.0[(rng.unit() * map.0.len() as f32) as usize % map.0.len()];
            let inside = target.pose.translation
                + target.pose.rotation
                    * (target.size
                        * vec3(
                            rng.range(-0.5, 0.5),
                            rng.range(-0.5, 0.5),
                            rng.range(-0.5, 0.5),
                        ));
            let mut origin = vec3(
                rng.range(lo.x - 20., hi.x + 20.),
                rng.range(lo.y - 2., hi.y + 5.),
                rng.range(lo.z - 20., hi.z + 20.),
            );
            if rng.unit() < 0.2 {
                // Start exactly on a column edge.
                origin.x = (origin.x / cell).round() * cell;
                origin.z = (origin.z / cell).round() * cell;
            }
            let dir = match (rng.unit() * 5.) as u32 {
                0 => rng.pick(&[
                    Vec3::X,
                    Vec3::NEG_X,
                    Vec3::Z,
                    Vec3::NEG_Z,
                    Vec3::Y,
                    Vec3::NEG_Y,
                ]),
                1 => vec3(rng.range(-1., 1.), rng.range(-1., 1.), rng.range(-1., 1.))
                    .normalize_or(Vec3::X),
                _ => (inside - origin).normalize_or(Vec3::NEG_Y),
            };
            let limit = rng.pick(&[0.5, 5., 60., 250., 3000.]);
            let indexed = map.ray_solids_indexed(origin, dir, limit);
            let full = Range::ray_solids(&map.0, origin, dir, limit);
            assert_eq!(
                indexed.map(|h| (h.surface, h.point, h.normal)),
                full.map(|h| (h.surface, h.point, h.normal)),
                "ray from {origin} along {dir} within {limit}"
            );
            rays += usize::from(full.is_some());

            let feet = inside - Vec3::Y * rng.range(0., 1.8)
                + vec3(rng.range(-0.6, 0.6), 0., rng.range(-0.6, 0.6));
            let height = rng.pick(&[0.68, 1.25, 1.75]);
            let full = map.solid_blocker_exhaustive(feet, height);
            assert_eq!(
                map.solid_blocker_indexed(feet, height),
                full,
                "body at {feet}, {height} m"
            );
            bodies += usize::from(full.is_some());
        }
        (rays, bodies)
    }

    #[test]
    fn indexed_queries_match_the_full_scan_on_every_map() {
        for (level, n) in [
            (Level::Range, 1500),
            (Level::Embassy, 1500),
            (Level::Castle, 600),
        ] {
            let map = level.build();
            let (rays, bodies) = compare(&map, n, 0x5eed + n as u64);
            assert!(
                rays > n / 4 && bodies > n / 8,
                "{level:?}: {rays} ray and {bodies} body hits of {n}"
            );
        }
    }

    #[test]
    fn rotated_thin_wide_moving_and_coincident_solids_stay_exact() {
        let mut rng = Rng(42);
        let mut map = Range::default();
        map.block("ground", vec3(0., -0.5, 0.), vec3(400., 1., 400.), 0);
        for i in 0..300 {
            let at = vec3(
                rng.range(-40., 40.),
                rng.range(0., 6.),
                rng.range(-40., 40.),
            );
            let size = match i % 3 {
                // Thin partitions and slats.
                0 => vec3(rng.range(0.01, 0.05), rng.range(1., 4.), rng.range(1., 12.)),
                1 => vec3(rng.range(0.2, 3.), rng.range(0.02, 0.1), rng.range(0.2, 3.)),
                _ => vec3(rng.range(0.3, 6.), rng.range(0.3, 6.), rng.range(0.3, 6.)),
            };
            map.block("crate", at, size, 0);
            if i % 2 == 0 {
                map.0.last_mut().unwrap().pose.rotation = Quat::from_euler(
                    EulerRot::YXZ,
                    rng.range(-3.2, 3.2),
                    rng.range(-0.6, 0.6),
                    rng.range(-0.6, 0.6),
                );
            }
        }
        // Exact duplicates: a ray meets both at the same distance and the later one wins.
        for _ in 0..20 {
            let copy = (rng.unit() * 300.) as usize + 1;
            let (pose, size) = (map.0[copy].pose, map.0[copy].size);
            map.block("twin", pose.translation, size, 0);
            map.0.last_mut().unwrap().pose.rotation = pose.rotation;
        }
        map.block("moving plate", vec3(4., 1., -10.), vec3(2., 2., 0.1), 0);
        let (rays, bodies) = compare(&map, 3000, 7);
        assert!(
            rays > 1000 && bodies > 300,
            "{rays} ray and {bodies} body hits"
        );

        // The plate moves without a rebuild; it is never in the grid.
        map.0.last_mut().unwrap().pose.translation.x = -25.;
        compare(&map, 500, 8);
        // Other solids move through solids_mut, which drops the grid.
        for s in map.solids_mut().iter_mut().skip(1).step_by(7) {
            s.pose.translation += vec3(3., 0., -2.);
        }
        compare(&map, 1000, 9);
        // Adding solids rebuilds the grid on the next query.
        map.block("late", vec3(10., 1., 10.), vec3(1., 2., 1.), 0);
        let grid = map.6.grid(&map.0);
        assert_eq!(grid.solids(), map.0.len());
        compare(&map, 500, 10);
    }

    #[test]
    fn rays_from_outside_the_grid_and_straight_down_visit_few_columns() {
        let mut map = Range::default();
        for x in 0..40 {
            for z in 0..40 {
                map.block(
                    "post",
                    vec3(x as f32 * 3., 1., z as f32 * 3.),
                    vec3(0.3, 2., 0.3),
                    0,
                );
            }
        }
        let grid = map.6.grid(&map.0);
        let mut seen = 0;
        grid.along(vec3(30., 50., 30.), Vec3::NEG_Y, 100., |_| {
            seen += 1;
            100.
        });
        assert!(seen <= 4, "a downward probe visits one column: {seen}");
        // From far outside, the first post stops the walk early.
        let hit = map
            .ray_solids_indexed(vec3(-500., 1., 0.), Vec3::X, 3000.)
            .unwrap();
        assert_eq!(hit.surface, 0);
        assert!((hit.point.x + 0.15).abs() < 1e-4, "{}", hit.point);
        let mut walked = 0;
        // Pretend the first column's post was hit at its face, 499.85 m along.
        grid.along(vec3(-500., 1., 0.), Vec3::X, 3000., |_| {
            walked += 1;
            499.85
        });
        assert!(walked < 20, "{walked}");
    }
}
