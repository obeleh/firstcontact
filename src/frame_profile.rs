//! Optional deep capture for FPS investigations. Keep the CPU and GPU clocks
//! separate. CPU spans describe wall time across threads, GPU intervals
//! belong to the frame that submitted them even when readback is delayed.
use super::{Combat, FrameLog};
use bevy::{
    diagnostic::FrameCount,
    log::{
        BoxedLayer,
        tracing_subscriber::{Layer, Registry, filter::filter_fn, layer::Context},
    },
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems,
        diagnostic::{DiagnosticsRecorder, GpuPassTimings, begin_diagnostics_frame},
        render_resource::PollType,
        renderer::RenderDevice,
    },
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap},
    ffi::{OsStr, OsString},
    io::{BufWriter, Write},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use thread_local::ThreadLocal;
use tracing::{Id, field::Visit, span::Attributes};

fn requested(flag: Option<&OsStr>, path: Option<&OsStr>) -> bool {
    flag == Some(OsStr::new("1")) && path.is_some_and(|p| !p.is_empty())
}

// Bevy caches system spans when systems are initialized, well before warm-up
// ends. Intern their names once. Never copy arbitrary event fields or logs.
pub(in crate::client) fn layer(app: &mut App) -> Option<BoxedLayer> {
    if !requested(
        std::env::var_os("FC_FRAME_PROFILE").as_deref(),
        std::env::var_os("FC_FRAME_LOG").as_deref(),
    ) {
        return None;
    }
    let cpu = CpuProfile::new();
    app.insert_resource(cpu.clone());
    Some(Box::new(cpu.with_filter(filter_fn(|meta| {
        meta.is_span()
            && matches!(
                meta.name(),
                "system"
                    | "system_commands"
                    | "schedule"
                    | "main app"
                    | "wait_for_render_app"
                    | "main_render_schedule"
                    | "present_frames"
                    | "finish_command_buffers"
                    | "queue_submit"
                    | "submit_command_buffers"
                    | "offscreen_queue_wait"
            )
    }))))
}

#[derive(Resource, Clone)]
pub(super) struct CpuProfile(Arc<Cpu>);

struct Cpu {
    origin: Instant,
    active: AtomicBool,
    labels: Mutex<HashMap<String, usize>>,
    // The hot path only locks the calling thread's own track. The renderer
    // collects all tracks once, after the last measured frame.
    tracks: ThreadLocal<Mutex<Track>>,
}

#[derive(Serialize, Default)]
struct Track {
    name: String,
    #[serde(skip)]
    stack: Vec<(u64, usize, u64)>,
    // [start ns, elapsed ns, label index]
    spans: Vec<(u64, u64, usize)>,
}

struct Label(usize);

struct Name(String);

impl Visit for Name {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "name" {
            self.0.push_str(&format!(" {value:?}"));
        }
    }

    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        if field.name() == "name" {
            self.0.push(' ');
            self.0.push_str(value);
        }
    }
}

impl CpuProfile {
    fn new() -> Self {
        Self(Arc::new(Cpu {
            origin: Instant::now(),
            active: AtomicBool::new(false),
            labels: default(),
            tracks: ThreadLocal::new(),
        }))
    }

    fn now(&self) -> u64 {
        self.0.origin.elapsed().as_nanos() as u64
    }

    fn track(&self) -> std::sync::MutexGuard<'_, Track> {
        self.0
            .tracks
            .get_or(|| {
                Mutex::new(Track {
                    name: std::thread::current().name().unwrap_or("worker").to_owned(),
                    ..default()
                })
            })
            .lock()
            .unwrap()
    }
}

impl Layer<Registry> for CpuProfile {
    fn on_new_span(&self, attrs: &Attributes, id: &Id, ctx: Context<Registry>) {
        let mut name = Name(attrs.metadata().name().to_owned());
        attrs.record(&mut name);
        let mut labels = self.0.labels.lock().unwrap();
        let next = labels.len();
        let index = *labels.entry(name.0).or_insert(next);
        ctx.span(id).unwrap().extensions_mut().insert(Label(index));
    }

    fn on_enter(&self, id: &Id, ctx: Context<Registry>) {
        if self.0.active.load(Ordering::Relaxed) {
            let span = ctx.span(id).unwrap();
            let index = span.extensions().get::<Label>().unwrap().0;
            self.track().stack.push((id.into_u64(), index, self.now()));
        }
    }

    fn on_exit(&self, id: &Id, _: Context<Registry>) {
        if self.0.active.load(Ordering::Relaxed) {
            let end = self.now();
            let mut track = self.track();
            // An enclosing scope may have started before warm-up ended.
            if let Some((entered, label, start)) = track.stack.last().copied()
                && entered == id.into_u64()
            {
                track.stack.pop();
                track.spans.push((start, end - start, label));
            }
        }
    }
}

pub(super) fn install(app: &mut App, path: &OsStr) -> bool {
    let Some(cpu) = app.world().get_resource::<CpuProfile>().cloned() else {
        return false;
    };
    let mut output = OsString::from(path);
    output.push(".profile.json");
    app.sub_app_mut(RenderApp)
        .insert_resource(cpu)
        .insert_resource(Capture {
            path: output.into(),
            ..default()
        })
        .add_systems(ExtractSchedule, extract)
        .add_systems(
            Render,
            (
                arm.after(begin_diagnostics_frame)
                    .before(RenderSystems::PrepareAssets),
                finish.after(RenderSystems::PostCleanup),
            ),
        );
    true
}

#[derive(Resource, Default)]
pub(super) struct Capture {
    path: PathBuf,
    frames: Vec<Frame>,
    current: Option<usize>,
    last: bool,
    summary: Option<BTreeMap<String, Vec<f64>>>,
    writer: Writer,
    previous_end: Option<u64>,
    returned: Arc<Mutex<Vec<(usize, GpuPassTimings)>>>,
}

#[derive(Serialize)]
struct Frame {
    frame: u32,
    waited_for: Option<u32>,
    start_ns: Option<u64>,
    extract_ns: u64,
    end_ns: u64,
    fixed_ms: f64,
    meshes: usize,
    combat: Option<Combat>,
    /// The `FC_SHOT` pose shown in this frame.
    pose: Option<usize>,
    gpu: Option<GpuFrame>,
}

#[derive(Serialize)]
struct GpuFrame {
    supported: bool,
    skipped: Vec<String>,
    invalid: Vec<String>,
    // [pass label, offset from this frame's first GPU sample in ms, duration in ms]
    passes: Vec<(String, f64, f64)>,
}

fn extract(
    log: Extract<Res<FrameLog>>,
    count: Extract<Res<FrameCount>>,
    cpu: Res<CpuProfile>,
    mut capture: ResMut<Capture>,
) {
    capture.current = None;
    if capture.writer.0.is_some() {
        if let Some(mut passes) = capture.summary.take() {
            passes.extend(
                log.passes
                    .iter()
                    .filter(|(k, _)| k.ends_with("/elapsed_cpu"))
                    .map(|(k, v)| (k.clone(), v.clone())),
            );
            super::write_report(&log, &passes);
        }
        return;
    }
    if log.warmup > 0 {
        return;
    }
    cpu.0.active.store(true, Ordering::Relaxed);
    let sample = capture.frames.len();
    if sample >= log.frame_ms.len() {
        return;
    }
    capture.current = Some(sample);
    capture.last = log.done;
    capture.frames.push(Frame {
        frame: count.0,
        waited_for: None,
        start_ns: None,
        extract_ns: cpu.now(),
        end_ns: 0,
        fixed_ms: log.sim_ms[sample],
        meshes: log.meshes[sample] as usize,
        combat: log.current_combat,
        pose: log.poses.last().map(|&(_, pose)| pose),
        gpu: None,
    });
}

fn arm(capture: Res<Capture>, mut recorder: ResMut<DiagnosticsRecorder>) {
    if let Some(index) = capture.current {
        let returned = capture.returned.clone();
        recorder.capture_pass_timestamps(move |data| returned.lock().unwrap().push((index, data)));
    }
}

fn finish(
    cpu: Res<CpuProfile>,
    mut capture: ResMut<Capture>,
    device: Res<RenderDevice>,
    mut recorder: ResMut<DiagnosticsRecorder>,
) {
    let end = cpu.now();
    let previous = capture.previous_end.replace(end);
    let Some(index) = capture.current.take() else {
        return;
    };
    let frame = &mut capture.frames[index];
    frame.start_ns = previous;
    frame.end_ns = end;
    if !capture.last {
        return;
    }

    cpu.0.active.store(false, Ordering::Relaxed);
    // One bounded drain *after* the measurement window, never a fence per
    // sample. This includes the tail even if the scripted run exits shortly.
    if let Err(e) = device.poll(PollType::Wait {
        submission_index: None,
        timeout: Some(Duration::from_secs(2)),
    }) {
        eprintln!("GPU profile drain incomplete: {e}");
    }
    recorder.collect_completed_frames();
    capture.join_results();
    capture.summary = Some(gpu_summary(&capture.frames));
    let report = cpu.take_report(std::mem::take(&mut capture.frames), end);
    let path = capture.path.clone();
    capture.writer.0 = Some(std::thread::spawn(move || match report.write(&path) {
        Ok(()) => println!("Frame profile written to {}", path.display()),
        Err(e) => eprintln!("Cannot write {}: {e}", path.display()),
    }));
}

// The application may close a few frames after a scripted capture. Finish
// writing the trace before the render app goes away.
#[derive(Default)]
struct Writer(Option<std::thread::JoinHandle<()>>);

impl Drop for Writer {
    fn drop(&mut self) {
        if let Some(writer) = self.0.take()
            && writer.join().is_err()
        {
            eprintln!("Frame profile writer failed");
        }
    }
}

fn gpu_summary(frames: &[Frame]) -> BTreeMap<String, Vec<f64>> {
    let mut passes = BTreeMap::<String, Vec<f64>>::new();
    for gpu in frames.iter().filter_map(|f| f.gpu.as_ref()) {
        let mut totals = BTreeMap::<&str, f64>::new();
        for (name, _, duration) in &gpu.passes {
            *totals.entry(name).or_default() += duration;
        }
        for name in gpu.invalid.iter().chain(&gpu.skipped) {
            totals.remove(name.as_str());
        }
        for (name, total) in totals {
            passes
                .entry(format!("render/pass/{name}/elapsed_gpu"))
                .or_default()
                .push(total);
        }
    }
    passes
}

#[derive(Serialize)]
struct Report {
    version: &'static str,
    frames: Vec<Frame>,
    labels: Vec<String>,
    threads: Vec<Track>,
}

impl Capture {
    pub(super) fn wait_for(&mut self, source: u32) {
        if let Some(index) = self.current {
            self.frames[index].waited_for = Some(source);
        }
    }

    fn join_results(&mut self) {
        for (index, result) in self.returned.lock().unwrap().drain(..) {
            self.frames[index].gpu = Some(GpuFrame {
                supported: result.supported,
                skipped: result.skipped,
                invalid: result.invalid,
                passes: result
                    .passes
                    .into_iter()
                    .map(|p| (p.label, p.start_ms, p.duration_ms))
                    .collect(),
            });
        }
    }
}

impl CpuProfile {
    fn take_report(&self, frames: Vec<Frame>, end: u64) -> Report {
        let threads = self
            .0
            .tracks
            .iter()
            .map(|track| {
                let mut track = std::mem::take(&mut *track.lock().unwrap());
                // The final render schedule and workers in the following pipelined
                // update may still be open. Clip them to the window boundary.
                for (_, label, start) in track.stack.drain(..) {
                    if start < end {
                        track.spans.push((start, end - start, label));
                    }
                }
                track
            })
            .collect();
        let mut labels = self.0.labels.lock().unwrap();
        let mut names = vec![String::new(); labels.len()];
        for (name, index) in labels.drain() {
            names[index] = name;
        }
        Report {
            version: crate::version(),
            frames,
            labels: names,
            threads,
        }
    }
}

impl Report {
    fn write(&self, path: &std::path::Path) -> std::io::Result<()> {
        let mut out = BufWriter::new(std::fs::File::create(path)?);
        serde_json::to_writer(&mut out, self)?;
        out.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::log::tracing_subscriber::prelude::*;
    use bevy::render::diagnostic::GpuPassTiming;

    #[test]
    fn only_an_explicit_recording_with_a_log_path_is_enabled() {
        let path = Some(OsStr::new("frames.txt"));
        let on = Some(OsStr::new("1"));
        assert!(requested(on, path));
        assert!(!requested(on, None));
        assert!(!requested(on, Some(OsStr::new(""))));
        for value in [None, Some("0"), Some("true"), Some("")] {
            assert!(!requested(value.map(OsStr::new), path));
        }
    }

    #[test]
    fn late_readbacks_preserve_frame_identity_and_incomplete_groups() {
        let mut capture = Capture::default();
        for frame in 20..23 {
            capture.frames.push(Frame {
                frame,
                waited_for: None,
                start_ns: None,
                extract_ns: 0,
                end_ns: 0,
                fixed_ms: 0.,
                meshes: 0,
                combat: None,
                pose: None,
                gpu: None,
            });
        }
        let pass = |name: &str, duration_ms| GpuPassTiming {
            label: name.to_owned(),
            start_ms: 0.,
            duration_ms,
        };
        capture.returned.lock().unwrap().extend([
            (
                2,
                GpuPassTimings {
                    supported: true,
                    passes: vec![pass("shadow", 1.), pass("shadow", 2.)],
                    ..default()
                },
            ),
            (
                0,
                GpuPassTimings {
                    supported: true,
                    invalid: vec!["shadow".into()],
                    passes: vec![pass("shadow", 5.), pass("opaque", 4.)],
                    ..default()
                },
            ),
        ]);
        capture.join_results();
        assert_eq!(capture.frames[0].gpu.as_ref().unwrap().passes[1].2, 4.);
        assert!(capture.frames[1].gpu.is_none());
        assert_eq!(capture.frames[2].gpu.as_ref().unwrap().passes.len(), 2);
        let summary = gpu_summary(&capture.frames);
        assert_eq!(summary["render/pass/shadow/elapsed_gpu"], [3.]);
        assert_eq!(summary["render/pass/opaque/elapsed_gpu"], [4.]);
    }

    #[test]
    fn cached_system_names_survive_warmup_and_open_scopes_end_at_the_boundary() {
        let cpu = CpuProfile::new();
        tracing::subscriber::with_default(Registry::default().with(cpu.clone()), || {
            let system = tracing::info_span!("system", name = "do_work", other = "ignored");
            system.in_scope(|| {});
            cpu.0.active.store(true, Ordering::Relaxed);
            let _schedule = tracing::info_span!("schedule", name = "Render").entered();
            system.in_scope(|| {});
            let end = cpu.now();
            cpu.0.active.store(false, Ordering::Relaxed);
            let report = cpu.take_report(vec![], end);
            assert_eq!(report.labels, ["system do_work", "schedule Render"]);
            let spans = &report.threads[0].spans;
            assert_eq!(spans.len(), 2);
            assert_eq!(spans[0].2, 0);
            assert_eq!(spans[1].0 + spans[1].1, end);
        });
    }
}
