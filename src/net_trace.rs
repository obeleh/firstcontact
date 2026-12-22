//! Optional client-only fixed tick samples. The game loop never waits for disk.
use bevy::math::Vec3;
use serde::Serialize;
use std::{
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering::Relaxed},
        mpsc::{self, SyncSender},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Default, Serialize)]
pub struct Sample {
    pub ms: u64,
    pub step_ms: f32,
    pub frames: u32,
    pub max_frame_ms: f32,
    pub seq: u64,
    pub server_tick: u64,
    pub tick_delta: u64,
    pub snapshots: usize,
    pub stale: usize,
    pub udp_frames: u64,
    pub udp_active: bool,
    pub since_snapshot_ms: f32,
    pub ack: u64,
    pub input_ack_ms: Option<f32>,
    pub replayed: usize,
    pub pending: usize,
    pub oldest_input_ms: f32,
    pub shift_mm: [f32; 3],
    pub correction_mm: f32,
    pub offset_mm: [f32; 3],
    pub applied_mm: f32,
    pub lead_mm: f32,
    pub reset: bool,
    pub life_change: bool,
    pub moving: bool,
    pub speed_mps: f32,
    pub vertical_mps: f32,
    pub lean: f32,
    pub height_m: f32,
    pub alive: bool,
    pub dropped: u64,
}

pub struct Trace {
    tx: SyncSender<Sample>,
    start: Instant,
    last: Instant,
    latest: Instant,
    frames: AtomicU32,
    max_us: AtomicU32,
    pub row: Sample,
    dropped: u64,
    ack: u64,
}

impl Trace {
    pub fn open(level: crate::sim::Level, latency: u64) -> Option<Self> {
        let dir = PathBuf::from(std::env::var_os("FIRST_CONTACT_NET_LOG")?);
        if dir.as_os_str().is_empty() {
            return None;
        }
        let (tx, rx) = mpsc::sync_channel(512);
        let tag = format!("{level:?}-{latency}ms");
        std::thread::Builder::new()
            .name("net-log".into())
            .spawn(move || {
                if let Err(e) = write_loop(&dir, &tag, rx) {
                    eprintln!("Network log disabled: {e}");
                }
            })
            .ok()?;
        let start = Instant::now();
        Some(Self {
            tx,
            start,
            last: start,
            latest: start,
            frames: AtomicU32::new(0),
            max_us: AtomicU32::new(0),
            row: Sample::default(),
            dropped: 0,
            ack: 0,
        })
    }
    pub fn frame(&self, dt: Duration) {
        self.frames.fetch_add(1, Relaxed);
        self.max_us
            .fetch_max(dt.as_micros().min(u32::MAX as u128) as u32, Relaxed);
    }
    pub fn finish(
        &mut self,
        view: &crate::playback::View,
        old_offset: Vec3,
        shift: Vec3,
        life_change: bool,
    ) {
        let (offset, lead, reset) = view.smoothing();
        self.row.offset_mm = (offset * 1000.).to_array();
        self.row.applied_mm = (shift + offset - old_offset).length() * 1000.;
        self.row.lead_mm = lead * 1000.;
        self.row.reset = reset;
        self.row.life_change = life_change;

        let now = Instant::now();
        let mut row = std::mem::take(&mut self.row);
        row.ms = self.start.elapsed().as_millis() as u64;
        row.step_ms = (now - self.last).as_secs_f32() * 1000.;
        self.last = now;
        row.frames = self.frames.swap(0, Relaxed);
        row.max_frame_ms = self.max_us.swap(0, Relaxed) as f32 / 1000.;
        row.since_snapshot_ms = (now - self.latest).as_secs_f32() * 1000.;
        if row.tick_delta > 0 {
            self.latest = now;
            self.ack = row.ack;
        }
        row.ack = self.ack;
        row.dropped = self.dropped;
        if self.tx.try_send(row).is_err() {
            self.dropped += 1;
        }
    }
}

const LIMIT: u64 = 8 * 1024 * 1024;
fn segment(dir: &Path, tag: &str) -> io::Result<BufWriter<File>> {
    fs::create_dir_all(dir)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = dir.join(format!("fc-net-{stamp}-{tag}.jsonl"));
    let file = File::create_new(&path)?;
    let mut logs: Vec<_> = fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let Some(name) = p.file_name().and_then(|v| v.to_str()) else {
                return false;
            };
            let Some(rest) = name
                .strip_prefix("fc-net-")
                .and_then(|n| n.strip_suffix("ms.jsonl"))
            else {
                return false;
            };
            let mut fields = rest.split('-');
            fields.next().is_some_and(|s| s.parse::<u128>().is_ok())
                && matches!(fields.next(), Some("Range" | "Embassy"))
                && fields.next().is_some_and(|s| s.parse::<u64>().is_ok())
                && fields.next().is_none()
        })
        .collect();
    logs.sort();
    for old in logs.iter().take(logs.len().saturating_sub(4)) {
        if old != &path {
            let _ = fs::remove_file(old);
        }
    }
    Ok(BufWriter::new(file))
}

fn write_loop(dir: &Path, tag: &str, rx: mpsc::Receiver<Sample>) -> io::Result<()> {
    let mut file = segment(dir, tag)?;
    let mut size = 0;
    let mut flush = Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(row) => {
                let line = serde_json::to_vec(&row)?;
                if size + line.len() as u64 + 1 > LIMIT {
                    file.flush()?;
                    file = segment(dir, tag)?;
                    size = 0;
                }
                file.write_all(&line)?;
                file.write_all(b"\n")?;
                size += line.len() as u64 + 1;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return file.flush(),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if flush.elapsed() >= Duration::from_millis(500) {
            file.flush()?;
            flush = Instant::now();
        }
    }
}

#[test]
fn keep_four_segments_without_removing_unrelated_files() {
    let dir = std::env::temp_dir().join(format!("fc-trace-{}", getrandom::u64().unwrap()));
    fs::create_dir(&dir).unwrap();
    let unrelated = dir.join("fc-net-other-Range-0ms.jsonl");
    File::create_new(&unrelated).unwrap();
    for _ in 0..6 {
        drop(segment(&dir, "Embassy-60ms").unwrap());
    }
    assert!(unrelated.is_file());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 5);
    fs::remove_dir_all(dir).unwrap();
}
