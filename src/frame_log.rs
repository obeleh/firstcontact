//! Opt-in frame timing capture for profiling stalls (#157). Set
//! `FC_FRAME_LOG` to a file path. The game then skips `FC_FRAME_WARMUP`
//! frames (default 180), records `FC_FRAME_COUNT` frames (default 720) and
//! writes a report to that file. It also prints the summary.
//!
//! The report gives:
//! - frame-time percentiles, the 1% low, and the frames in the 14–29 FPS
//!   band from the original report;
//! - the fixed simulation time per frame (every fixed step in that frame);
//! - with `FC_FRAME_PASSES=1`, each render pass from Bevy's render
//!   diagnostics. CPU time is always there, GPU time only where the backend
//!   supports timestamp queries.
//!
//! - the number of meshes visible to any camera or shadow view each frame, a stand-in
//!   for draw work that does not depend on the GPU (#170);
//! - with `FC_SHOT`, the sample at which each scripted pose begins, so the
//!   frame times can be split by view.
//!
//! Built with `fps-profile`, the game also takes the `FC_PROBE` switches and
//! the `FC_MESH_CENSUS` report described in `frame_census.rs`.
//!
//! The raw frame times follow, so runs can be compared afterwards. Without
//! `FC_FRAME_LOG` nothing is added. The pass diagnostics are separate
//! because their timestamp queries add work to every frame.
use bevy::app::{RunFixedMainLoop, RunFixedMainLoopSystems};
use bevy::diagnostic::DiagnosticsStore;
use bevy::prelude::*;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

#[cfg(feature = "fps-profile")]
#[path = "frame_profile.rs"]
pub(super) mod profile;

#[cfg(feature = "fps-profile")]
#[path = "frame_census.rs"]
mod census;

const WARMUP: u32 = 180;
const FRAMES: usize = 720;

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "fps-profile", derive(serde::Serialize))]
struct Combat {
    hp: u8,
    replay: bool,
    local_light: bool,
    remote_lights: usize,
    smoke: usize,
}

#[derive(Resource)]
pub struct FrameLog {
    path: PathBuf,
    warmup: u32,
    frames: usize,
    frame_ms: Vec<f64>,
    sim_ms: Vec<f64>,
    sim_started: Option<Instant>,
    sim_this_frame: f64,
    meshes: Vec<f64>,
    sizes: BTreeMap<(u32, u32, u32, u32), usize>,
    passes: BTreeMap<String, Vec<f64>>,
    seen: BTreeMap<String, Instant>,
    combat: Vec<(usize, Combat)>,
    /// The sample at which each `FC_SHOT` pose begins, and the pose's index.
    poses: Vec<(usize, usize)>,
    #[cfg(feature = "fps-profile")]
    current_combat: Option<Combat>,
    done: bool,
}

impl FrameLog {
    fn new(path: PathBuf, warmup: u32, frames: usize) -> Self {
        Self {
            path,
            warmup,
            frames: frames.max(1),
            frame_ms: Vec::new(),
            sim_ms: Vec::new(),
            sim_started: None,
            sim_this_frame: 0.,
            meshes: Vec::new(),
            sizes: BTreeMap::new(),
            passes: BTreeMap::new(),
            seen: BTreeMap::new(),
            combat: Vec::new(),
            poses: Vec::new(),
            #[cfg(feature = "fps-profile")]
            current_combat: None,
            done: false,
        }
    }
}

/// Adds the capture when `FC_FRAME_LOG` is set. Call after the default
/// plugins, because the render diagnostics need the render app.
pub fn install(app: &mut App, offscreen: bool) {
    // Probes and the mesh census also work without a frame log.
    #[cfg(feature = "fps-profile")]
    census::install(app);
    let Some(path) = std::env::var_os("FC_FRAME_LOG") else {
        return;
    };
    let number = |key: &str, default: usize| {
        std::env::var(key)
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(default)
    };
    let passes = std::env::var_os("FC_FRAME_PASSES").is_some_and(|v| v != "0");
    #[cfg(feature = "fps-profile")]
    let passes = profile::install(app, &path) || passes;
    if passes {
        app.add_plugins(bevy::render::diagnostic::RenderDiagnosticsPlugin);
    }
    let queue_limit = number("FC_FRAME_QUEUE", 0);
    if queue_limit > 0 && offscreen && std::env::var_os("FC_SHOT_TIMING_ONLY").is_some() {
        limit_queued_frames(app, queue_limit);
    }
    app.insert_resource(FrameLog::new(
        path.into(),
        number("FC_FRAME_WARMUP", WARMUP as usize) as u32,
        number("FC_FRAME_COUNT", FRAMES),
    ))
    .add_systems(
        RunFixedMainLoop,
        (
            sim_start.in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
            sim_end.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop),
        ),
    )
    .add_systems(Last, (combat, record).chain());
}

// Image targets have no swapchain backpressure. Without a limit we
// measured over 100 outstanding frames on Metal, enough to charge a
// GPU stall to the wrong camera or the wrong side of an A/B test.
fn limit_queued_frames(app: &mut App, limit: usize) {
    use bevy::render::{
        Render, RenderApp, RenderSystems,
        render_resource::PollType,
        renderer::{RenderDevice, RenderQueue},
    };
    let mut pending = std::collections::VecDeque::new();
    app.sub_app_mut(RenderApp).add_systems(
        Render,
        (move |queue: Res<RenderQueue>, device: Res<RenderDevice>,
            #[cfg(feature = "fps-profile")] count: Res<bevy::diagnostic::FrameCount>,
            #[cfg(feature = "fps-profile")] capture: Option<ResMut<profile::Capture>>| {
            // An empty submission after the graph gives us an ordered
            // completion marker without a readback or a full queue drain.
            let marker = queue.submit([]);
            #[cfg(feature = "fps-profile")]
            let marker = (marker, count.0);
            pending.push_back(marker);
            if pending.len() >= limit {
                let marker = pending.pop_front().unwrap();
                #[cfg(feature = "fps-profile")]
                let (marker, source) = marker;
                #[cfg(feature = "fps-profile")]
                if let Some(mut capture) = capture {
                    capture.wait_for(source);
                }
                #[cfg(feature = "fps-profile")]
                let _wait = tracing::info_span!("offscreen_queue_wait").entered();
                device
                    .poll(PollType::Wait {
                        submission_index: Some(marker),
                        timeout: None,
                    })
                    .expect("waiting for offscreen frame completion");
            }
        })
        .in_set(RenderSystems::Cleanup),
    );
}

// Time<Real> covers the interval since the preceding update. Save
// that update's state, including the last frame of warm-up. Rendering
// may be pipelined, so transitions are timing markers, not GPU fences.
fn combat(
    mut log: ResMut<FrameLog>,
    time: Res<Time<Real>>,
    (player, killcam): (Res<super::Player>, Res<super::killcam::Killcam>),
    local: Query<&PointLight, With<super::muzzle_flash::LocalFlashLight>>,
    remote: Query<&PointLight, With<super::muzzle_flash::RemoteFlashLight>>,
    smoke: Query<
        (),
        (
            With<bevy::light::FogVolume>,
            Without<super::shafts::WorldHaze>,
        ),
    >,
    mut previous: Local<Option<Combat>>,
) {
    if log.done {
        return;
    }
    let current = Combat {
        hp: player.health.hp,
        replay: killcam.replay.is_some(),
        local_light: local.iter().any(|light| light.intensity > 0.),
        remote_lights: remote.iter().filter(|light| light.intensity > 0.).count(),
        smoke: smoke.iter().count(),
    };
    #[cfg(feature = "fps-profile")]
    {
        log.current_combat = Some(current);
    }
    let state = previous.replace(current).unwrap_or(current);
    if !time.delta().is_zero()
        && log.warmup == 0
        && log.combat.last().is_none_or(|(_, last)| *last != state)
    {
        let index = log.frame_ms.len();
        log.combat.push((index, state));
    }
}

fn sim_start(mut log: ResMut<FrameLog>) {
    log.sim_started = Some(Instant::now());
}

fn sim_end(mut log: ResMut<FrameLog>) {
    if let Some(start) = log.sim_started.take() {
        log.sim_this_frame += start.elapsed().as_secs_f64() * 1000.;
    }
}

#[allow(clippy::too_many_arguments)]
fn record(
    mut log: ResMut<FrameLog>,
    time: Res<Time<Real>>,
    store: Option<Res<DiagnosticsStore>>,
    meshes: Query<&ViewVisibility, With<Mesh3d>>,
    window: Query<&Window, With<bevy::window::PrimaryWindow>>,
    camera: Query<&Camera, With<Camera3d>>,
    shots: Option<Res<super::dev_shot::Shots>>,
    #[cfg(feature = "fps-profile")] profile: Option<Res<profile::CpuProfile>>,
) {
    let sim = std::mem::take(&mut log.sim_this_frame);
    if log.done {
        return;
    }
    // The first frame after start-up has no duration yet.
    let frame = time.delta_secs_f64() * 1000.;
    if frame <= 0. {
        return;
    }
    if log.warmup > 0 {
        log.warmup -= 1;
        return;
    }
    if let (Ok(window), Ok(camera)) = (window.single(), camera.single())
        && let Some(world) = camera.physical_viewport_size()
    {
        let size = window.physical_size();
        *log.sizes
            .entry((size.x, size.y, world.x, world.y))
            .or_default() += 1;
    }
    log.frame_ms.push(frame);
    log.sim_ms.push(sim);
    // After the last pose the view stays on it until the game exits.
    if let Some((Some(pose), _, _)) = shots.map(|shots| shots.progress())
        && log.poses.last().is_none_or(|&(_, last)| last != pose)
    {
        let sample = log.frame_ms.len() - 1;
        log.poses.push((sample, pose));
    }
    let visible = meshes.iter().filter(|v| v.get()).count();
    log.meshes.push(visible as f64);
    for diagnostic in store.iter().flat_map(|store| store.iter()) {
        let path = diagnostic.path().as_str();
        // Bevy also counts shader invocations and primitives; keep the timings.
        let timing = path.ends_with("/elapsed_cpu") || path.ends_with("/elapsed_gpu");
        if !path.starts_with("render/") || !timing {
            continue;
        }
        let Some(m) = diagnostic.measurement() else {
            continue;
        };
        if log.seen.get(path).is_some_and(|&at| at >= m.time) {
            continue;
        }
        log.seen.insert(path.to_owned(), m.time);
        log.passes.entry(path.to_owned()).or_default().push(m.value);
    }
    if log.frame_ms.len() >= log.frames {
        log.done = true;
        // The profiler writes this on the next extraction, outside the last
        // measured render interval. Keep formatting and disk I/O off its clock.
        #[cfg(feature = "fps-profile")]
        if profile.is_some() {
            return;
        }
        write_report(&log, &log.passes);
    }
}

fn write_report(log: &FrameLog, passes: &BTreeMap<String, Vec<f64>>) {
    let text = report(
        crate::version(),
        &log.frame_ms,
        &log.sim_ms,
        &log.meshes,
        passes,
        &log.sizes,
        &log.combat,
        &log.poses,
    );
    let summary: String = text
        .lines()
        .take_while(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    match std::fs::write(&log.path, &text) {
        Ok(()) => println!("{summary}\nFrame log written to {}", log.path.display()),
        Err(e) => eprintln!(
            "{summary}\nCannot write the frame log {}: {e}",
            log.path.display()
        ),
    }
}

/// Percentiles of a set of millisecond samples.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stats {
    count: usize,
    p50: f64,
    p95: f64,
    p99: f64,
    max: f64,
    /// Mean of the slowest 1% of samples (at least one).
    worst_1pct: f64,
}

/// Nearest-rank percentiles; `None` without samples.
fn stats(samples: &[f64]) -> Option<Stats> {
    if samples.is_empty() {
        return None;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    let rank = |p: f64| sorted[((p * n as f64).ceil() as usize).clamp(1, n) - 1];
    let worst = n.div_ceil(100);
    Some(Stats {
        count: n,
        p50: rank(0.50),
        p95: rank(0.95),
        p99: rank(0.99),
        max: sorted[n - 1],
        worst_1pct: sorted[n - worst..].iter().sum::<f64>() / worst as f64,
    })
}

fn line(s: &Stats) -> String {
    format!(
        "{:.2} / {:.2} / {:.2} / {:.2} ms (p50 / p95 / p99 / max, {} samples)",
        s.p50, s.p95, s.p99, s.max, s.count
    )
}

/// The written report: a summary block, a blank line, then details.
#[allow(clippy::too_many_arguments)]
fn report(
    version: &str,
    frame_ms: &[f64],
    sim_ms: &[f64],
    meshes: &[f64],
    passes: &BTreeMap<String, Vec<f64>>,
    sizes: &BTreeMap<(u32, u32, u32, u32), usize>,
    combat: &[(usize, Combat)],
    poses: &[(usize, usize)],
) -> String {
    let mut out = format!("First Contact v{version} frame log\n");
    if let Some(f) = stats(frame_ms) {
        let fps = |ms: f64| if ms > 0. { 1000. / ms } else { f64::INFINITY };
        let band = frame_ms
            .iter()
            .filter(|&&ms| (14.0..=29.0).contains(&fps(ms)))
            .count();
        out += &format!("frame time: {}\n", line(&f));
        out += &format!(
            "1% low: {:.1} FPS, median {:.1} FPS\n",
            fps(f.worst_1pct),
            fps(f.p50)
        );
        let on_time = frame_ms.iter().filter(|&&ms| ms <= 5.).count();
        out += &format!("frames within 5 ms (200 FPS): {on_time} / {}\n", f.count);
        // A single hitch and sustained low FPS can have the same maximum.
        for target in [150, 120, 110, 100] {
            let budget_ms = 1000. / f64::from(target);
            let mut slow = 0;
            let mut streak = 0;
            let mut longest = 0;
            for &ms in frame_ms {
                if ms > budget_ms {
                    slow += 1;
                    streak += 1;
                    longest = longest.max(streak);
                } else {
                    streak = 0;
                }
            }
            out += &format!(
                "frames below {target} FPS (>{budget_ms:.2} ms): {slow} / {}, longest streak {longest} frames\n",
                f.count
            );
        }
        out += &format!("frames at 14–29 FPS: {band} / {}\n", f.count);
    }
    if let Some(s) = stats(sim_ms) {
        out += &format!("fixed simulation per frame: {}\n", line(&s));
    }
    if let Some(m) = stats(meshes) {
        out += &format!(
            "visible meshes: {:.0} / {:.0} / {:.0} (p50 / p95 / max)\n",
            m.p50, m.p95, m.max
        );
    }
    for ((w, h, x, y), count) in sizes {
        out += &format!("window {w}x{h}, world {x}x{y}: {count} frames\n");
    }
    if passes.is_empty() {
        out += "render passes: not recorded, set FC_FRAME_PASSES=1\n";
    } else if !passes.keys().any(|p| p.ends_with("/elapsed_gpu")) {
        out += "GPU pass times: none, this backend reports no GPU timestamps\n";
    }
    if !passes.is_empty() {
        out += "\nrender passes:\n";
    }
    for (path, values) in passes {
        if let Some(s) = stats(values) {
            out += &format!("{path}: {}\n", line(&s));
        }
    }
    if !combat.is_empty() {
        out += "\ncombat changes (sample hp killcam local_light remote_lights smoke):\n";
        for (index, c) in combat {
            out += &format!(
                "{index} {} {} {} {} {}\n",
                c.hp,
                u8::from(c.replay),
                u8::from(c.local_light),
                c.remote_lights,
                c.smoke
            );
        }
    }
    if !poses.is_empty() {
        out += "\npose changes (sample pose):\n";
        for (index, pose) in poses {
            out += &format!("{index} {pose}\n");
        }
    }
    out += "\nframe times, ms:\n";
    out += &frame_ms
        .iter()
        .map(|ms| format!("{ms:.3}"))
        .collect::<Vec<_>>()
        .join("\n");
    out.push('\n');
    out
}

/// With `FC_HEARTBEAT` set to a file path, the game rewrites that file with
/// its frame number about twice a second. A watchdog outside the game can
/// then tell a hung renderer from a slow one and stop it.
pub fn heartbeat(app: &mut App) {
    let Some(path) = std::env::var_os("FC_HEARTBEAT") else {
        return;
    };
    let path = PathBuf::from(path);
    let mut last: Option<Instant> = None;
    let mut frame = 0u64;
    app.add_systems(Last, move || {
        frame += 1;
        if last.is_none_or(|at| at.elapsed().as_millis() >= 500) {
            last = Some(Instant::now());
            let _ = std::fs::write(&path, frame.to_string());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_use_nearest_rank_and_the_1pct_low_averages_the_slowest_frames() {
        // 1..=200 ms: p50 is the 100th, p99 the 198th; the slowest 1% is
        // the two slowest frames.
        let samples: Vec<f64> = (1..=200).rev().map(f64::from).collect();
        let s = stats(&samples).unwrap();
        assert_eq!(
            (s.count, s.p50, s.p95, s.p99, s.max),
            (200, 100., 190., 198., 200.)
        );
        assert_eq!(s.worst_1pct, 199.5);
        assert_eq!(stats(&[7.]).unwrap().worst_1pct, 7.);
        assert_eq!(stats(&[]), None);
    }

    #[test]
    fn five_milliseconds_counts_as_meeting_the_200_fps_budget() {
        let text = report(
            "test",
            &[4., 5., 5.001],
            &[],
            &[],
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[(
                0,
                Combat {
                    hp: 100,
                    replay: false,
                    local_light: false,
                    remote_lights: 1,
                    smoke: 0,
                },
            )],
            &[(0, 3), (2, 4)],
        );
        assert!(text.contains(
            "\n0 100 0 0 1 0\n\npose changes (sample pose):\n0 3\n2 4\n\nframe times, ms:"
        ));
        assert!(text.contains("frames within 5 ms (200 FPS): 2 / 3"));
    }

    #[test]
    fn exact_frame_budgets_break_streaks_and_the_last_streak_counts() {
        let text = report(
            "test",
            &[
                6.667,
                1000. / 150.,
                8.334,
                1000. / 120.,
                11.,
                10.,
                1000. / 110.,
                9.09091,
                10.001,
                25.,
            ],
            &[],
            &[],
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[],
            &[],
        );
        assert!(text.contains("frames below 150 FPS (>6.67 ms): 9 / 10, longest streak 8 frames"));
        assert!(text.contains("frames below 120 FPS (>8.33 ms): 7 / 10, longest streak 6 frames"));
        assert!(text.contains("frames below 110 FPS (>9.09 ms): 5 / 10, longest streak 3 frames"));
        assert!(text.contains("frames below 100 FPS (>10.00 ms): 3 / 10, longest streak 2 frames"));
    }

    #[test]
    fn the_report_counts_the_stall_band_and_says_when_gpu_times_are_missing() {
        // 40 ms is 25 FPS, in the band; 10 ms and 100 ms are not.
        let frames = [10., 40., 40., 100.];
        let mut passes = BTreeMap::new();
        passes.insert("render/opaque_3d/elapsed_cpu".to_owned(), vec![1.0, 2.0]);
        let text = report(
            "1.2.3",
            &frames,
            &[0.5; 4],
            &[1200.; 4],
            &passes,
            &BTreeMap::new(),
            &[],
            &[],
        );
        assert!(
            text.starts_with("First Contact v1.2.3 frame log\n"),
            "{text}"
        );
        assert!(text.contains("frames at 14–29 FPS: 2 / 4\n"), "{text}");
        assert!(text.contains("1% low: 10.0 FPS"), "{text}");
        assert!(
            text.contains("visible meshes: 1200 / 1200 / 1200 (p50 / p95 / max)\n"),
            "{text}"
        );
        assert!(text.contains("no GPU timestamps"), "{text}");
        assert!(
            text.contains("render/opaque_3d/elapsed_cpu: 1.00 / 2.00"),
            "{text}"
        );
        assert!(text.ends_with("\n40.000\n40.000\n100.000\n"), "{text}");
        let without = report(
            "1.2.3",
            &frames,
            &[0.5; 4],
            &[1200.; 4],
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[],
            &[],
        );
        assert!(
            without.contains("not recorded, set FC_FRAME_PASSES=1"),
            "{without}"
        );
        assert!(!without.contains("no GPU timestamps"), "{without}");

        passes.insert("render/opaque_3d/elapsed_gpu".to_owned(), vec![0.7]);
        let text = report(
            "1.2.3",
            &frames,
            &[0.5; 4],
            &[1200.; 4],
            &passes,
            &BTreeMap::new(),
            &[],
            &[],
        );
        assert!(!text.contains("no GPU timestamps"), "{text}");
        assert!(
            text.contains("render/opaque_3d/elapsed_gpu: 0.70"),
            "{text}"
        );
    }
}
