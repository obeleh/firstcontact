//! Times how long a smoke cloud takes to fill its space on every bundled
//! map, and how long a sight line through one takes.
//!
//!     cargo run --release -p fc-sim --features test-support --example smoke_fill
//!
//! Run it from the repository root so the maps under `assets/` load.

use bevy::math::{Vec3, vec3};
use fc_sim::sim::{Level, Range, Smoke, maps, smoke_fill::Fill};
use std::hint::black_box;
use std::time::Instant;

fn measure(name: &str, map: &Range, spawns: &[[f32; 2]]) {
    let (mut fills, mut sights, mut volumes) = (vec![], vec![], vec![]);
    for k in 0..60 {
        let [x, z] = spawns[k % spawns.len()];
        let x = x + (k as f32 * 7.3) % 40. - 20.;
        let z = z + (k as f32 * 11.9) % 40. - 20.;
        let Some(ground) = map.spawn_height(x, z) else {
            continue;
        };
        let at = vec3(x, ground + 0.05, z);
        let start = Instant::now();
        volumes.push(Fill::new(map, at, 5.).volume());
        fills.push(start.elapsed().as_secs_f32() * 1e3);
        let mut cloud = Smoke::new(at);
        cloud.settle(map);
        cloud.fill_now();
        cloud.age = 8.;
        let start = Instant::now();
        for i in 0..200 {
            let turn = i as f32 * 0.4;
            let aside = vec3(turn.cos(), 0., turn.sin());
            let eye = at + Vec3::Y * 1.6 + aside * (4. + i as f32 * 0.1);
            black_box(cloud.blocks(eye, eye - aside * 30. + Vec3::X * (i % 9) as f32));
        }
        sights.push(start.elapsed().as_secs_f32() * 1e6 / 200.);
    }
    let middle = |v: &mut Vec<f32>| {
        v.sort_by(f32::total_cmp);
        (v[v.len() / 2], v[v.len() - 1])
    };
    let (fill, sight, volume) = (
        middle(&mut fills),
        middle(&mut sights),
        middle(&mut volumes),
    );
    println!(
        "{name}: fill {:.1} ms, worst {:.1}; sight line {:.1} us, worst {:.1}; {:.0} m3",
        fill.0, fill.1, sight.0, sight.1, volume.0
    );
}

fn main() {
    let mut names: Vec<_> = std::fs::read_dir("assets/maps")
        .expect("run it from the repository root")
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| Some(n.strip_suffix(".map.json")?.to_owned()))
        .collect();
    names.sort();
    for name in names {
        let level = match name.as_str() {
            "range" => Level::Range,
            "embassy" => Level::Embassy,
            _ => Level::Castle,
        };
        let text = std::fs::read(format!("assets/maps/{name}.map.json")).unwrap();
        let file: maps::MapFile = serde_json::from_slice(&text).unwrap();
        let spawns: Vec<_> = file.spawns.iter().map(|s| s.pos).collect();
        measure(&name, &file.to_range(level).unwrap(), &spawns);
    }
}
