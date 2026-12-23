//! Times ray casts and body overlaps against a map's box solids, through the
//! spatial index and with the full scan it replaced (#158), and checks that
//! both give the same answer for every query.
//!
//!     cargo run --release -p fc-sim --features test-support --example solid_queries
//!
//! Run it from the repository root so the maps under `assets/` load.

use bevy::math::{EulerRot, Quat, Vec3, vec3};
use fc_sim::sim::{Level, Range, maps, solid_index};
use std::hint::black_box;
use std::sync::atomic::Ordering;
use std::time::Instant;

const QUERIES: usize = 20_000;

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
}

#[derive(Clone, Copy)]
enum Query {
    Ray(Vec3, Vec3, f32),
    Body(Vec3, f32),
}

/// Time each query and count the solids it tested. Returns (p50, p99, max)
/// in microseconds, the mean solids tested, and the answers.
fn measure(
    queries: &[Query],
    run: impl Fn(Query) -> Option<usize>,
) -> ([f64; 3], f64, Vec<Option<usize>>) {
    let mut times = Vec::with_capacity(queries.len());
    let mut answers = Vec::with_capacity(queries.len());
    solid_index::TESTED.store(0, Ordering::Relaxed);
    for &q in queries {
        let start = Instant::now();
        let answer = black_box(run(black_box(q)));
        times.push(start.elapsed().as_secs_f64() * 1e6);
        answers.push(answer);
    }
    let tested = solid_index::TESTED.load(Ordering::Relaxed) as f64 / queries.len() as f64;
    times.sort_by(f64::total_cmp);
    let at = |q: f64| times[((times.len() - 1) as f64 * q) as usize];
    ([at(0.5), at(0.99), at(1.)], tested, answers)
}

fn main() {
    println!(
        "{:<8} {:<14} {:>7} {:>9} | {:>8} {:>8} {:>8} {:>8} | {:>8} {:>8} {:>8} {:>8} | {:>7}",
        "map",
        "query",
        "solids",
        "hits",
        "p50 us",
        "p99 us",
        "max us",
        "tested",
        "p50 us",
        "p99 us",
        "max us",
        "tested",
        "speedup"
    );
    println!("{:<41} | {:^35} | {:^35} |", "", "full scan", "indexed");
    for level in [Level::Range, Level::Embassy, Level::Castle] {
        let map = level.build();
        let spawns: Vec<Vec3> = (0..maps::load(level).map(|m| m.5.spawns.len()).unwrap_or(1))
            .map(|slot| level.spawn(slot).feet)
            .collect();
        let mut rng = Rng(0x158);
        let near_spawn = |rng: &mut Rng| {
            let s = spawns[(rng.unit() * spawns.len() as f32) as usize % spawns.len()];
            s + vec3(
                rng.range(-15., 15.),
                rng.range(0., 0.3),
                rng.range(-15., 15.),
            )
        };
        let shots: Vec<_> = (0..QUERIES)
            .map(|_| {
                let eye = near_spawn(&mut rng) + Vec3::Y * 1.6;
                let dir = Quat::from_euler(
                    EulerRot::YXZ,
                    rng.range(-3.2, 3.2),
                    rng.range(-0.25, 0.25),
                    0.,
                ) * Vec3::NEG_Z;
                Query::Ray(eye, dir, 250.)
            })
            .collect();
        let probes: Vec<_> = (0..QUERIES)
            .map(|_| Query::Ray(near_spawn(&mut rng) + Vec3::Y * 0.15, Vec3::NEG_Y, 0.45))
            .collect();
        let heights: Vec<_> = (0..QUERIES)
            .map(|_| {
                let p = near_spawn(&mut rng);
                Query::Ray(
                    vec3(p.x, maps::MAX_COORD * 0.5, p.z),
                    Vec3::NEG_Y,
                    maps::MAX_COORD,
                )
            })
            .collect();
        let bodies: Vec<_> = (0..QUERIES)
            .map(|_| {
                let height = [0.68, 1.25, 1.75][(rng.unit() * 3.) as usize % 3];
                Query::Body(near_spawn(&mut rng), height)
            })
            .collect();
        let full = |q| match q {
            Query::Ray(o, d, l) => Range::ray_solids(&map.0, o, d, l).map(|h| h.surface),
            Query::Body(feet, h) => map.solid_blocker_exhaustive(feet, h),
        };
        let indexed = |q| match q {
            Query::Ray(o, d, l) => map.ray_solids_indexed(o, d, l).map(|h| h.surface),
            Query::Body(feet, h) => map.solid_blocker_indexed(feet, h),
        };
        // Build the grid before timing.
        let start = Instant::now();
        indexed(probes[0]);
        let build_ms = start.elapsed().as_secs_f64() * 1e3;
        for (name, queries) in [
            ("shot 250 m", &shots),
            ("ground probe", &probes),
            ("surface height", &heights),
            ("body overlap", &bodies),
        ] {
            let (a, a_tested, a_answers) = measure(queries, full);
            let (b, b_tested, b_answers) = measure(queries, indexed);
            assert_eq!(
                a_answers, b_answers,
                "{level:?} {name}: the index changed an answer"
            );
            let hits = a_answers.iter().filter(|h| h.is_some()).count();
            println!(
                "{:<8} {:<14} {:>7} {:>9} | {:>8.2} {:>8.2} {:>8.1} {:>8.1} | {:>8.2} {:>8.2} {:>8.1} {:>8.1} | {:>6.1}x",
                format!("{level:?}"),
                name,
                map.0.len(),
                format!("{hits}/{}", queries.len()),
                a[0],
                a[1],
                a[2],
                a_tested,
                b[0],
                b[1],
                b[2],
                b_tested,
                a[1] / b[1]
            );
        }
        println!(
            "{:<8} grid built in {build_ms:.2} ms; every answer matched the full scan",
            format!("{level:?}")
        );
    }
}
