//! End-to-end integration tests for `fc-map-convert` (Issue #56).
//!
//! Exercises the compiled `fc-map-convert` binary on original synthetic
//! fixtures, verifies overwrite protection and nonzero exit codes on errors,
//! and launches the real headless `first-contact --server` binary against the
//! converted `.map.json` to prove the #34 loader accepts the output and reports
//! the exact matching SHA-256 revision.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const CONVERTER: &str = env!("CARGO_BIN_EXE_fc-map-convert");
const SERVER: &str = env!("CARGO_BIN_EXE_first-contact");

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "fc-map-convert-it-{tag}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn synthetic_range_json() -> &'static str {
    r#"{
  "format": "fc-source-v1",
  "id": "range",
  "units_per_meter": 1.0,
  "spawns": [
    { "pos": [-8.0, 8.0], "yaw_deg": 0.0 },
    { "pos": [8.0, 8.0], "yaw_deg": 0.0 },
    { "pos": [-8.0, -8.0], "yaw_deg": 180.0 },
    { "pos": [8.0, -8.0], "yaw_deg": 180.0 }
  ],
  "brushes": [
    { "material": "soil", "pos": [0.0, -0.25, 0.0], "size": [48.0, 0.5, 48.0] },
    { "material": "concrete", "pos": [0.0, 1.0, 0.0], "size": [6.0, 2.0, 0.4], "color": 9799030 },
    { "material": "masonry", "pos": [-4.0, 0.6, -3.0], "rot_deg": [0.0, 35.0, 0.0], "size": [2.4, 1.2, 0.5] }
  ],
  "props": [
    { "kind": "pine", "pos": [12.0, 0.0, -12.0], "rot_deg": [0.0, 20.0, 0.0], "scale": [1.1, 1.1, 1.1] },
    { "kind": "rock", "pos": [-11.0, 0.0, 4.0], "scale": [0.9, 0.9, 0.9] }
  ]
}"#
}

fn await_line(child: &mut Child, needle: &str, timeout: Duration) -> Result<String, String> {
    let stdout = child.stdout.take().expect("piped stdout");
    let (tx, rx) = mpsc::channel();
    let needle_owned = needle.to_owned();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if line.contains(&needle_owned) {
                        let _ = tx.send(line.trim().to_owned());
                        break;
                    }
                }
            }
        }
    });
    let deadline = Instant::now() + timeout;
    rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .map_err(|_| format!("timed out waiting for '{needle}'"))
}

fn write_embassy_stub(maps_dir: &Path) {
    let repo_embassy = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/maps/embassy.map.json");
    if repo_embassy.exists() {
        std::fs::copy(repo_embassy, maps_dir.join("embassy.map.json"))
            .expect("stage embassy map");
    }
}

#[test]
fn cli_converts_synthetic_fixture_and_headless_server_loads_matching_revision() {
    let dir = temp_dir("e2e");
    let src = dir.join("courtyard.fcsrc.json");
    let maps_dir = dir.join("assets/maps");
    std::fs::create_dir_all(&maps_dir).unwrap();
    write_embassy_stub(&maps_dir);
    let out = maps_dir.join("range.map.json");
    std::fs::write(&src, synthetic_range_json()).unwrap();

    let status = Command::new(CONVERTER)
        .args([
            "--input",
            src.to_str().unwrap(),
            "--output",
            out.to_str().unwrap(),
        ])
        .output()
        .expect("run fc-map-convert");
    assert!(
        status.status.success(),
        "converter failed: {}",
        String::from_utf8_lossy(&status.stderr)
    );
    let stdout = String::from_utf8_lossy(&status.stdout);
    let rev = stdout
        .split_whitespace()
        .skip_while(|w| *w != "revision")
        .nth(1)
        .expect("revision token in converter output")
        .to_owned();

    // Second invocation without --force must fail cleanly without touching the output.
    let before = std::fs::read(&out).unwrap();
    let blocked = Command::new(CONVERTER)
        .args([
            "--input",
            src.to_str().unwrap(),
            "--output",
            out.to_str().unwrap(),
        ])
        .output()
        .expect("run overwrite check");
    assert!(!blocked.status.success());
    assert_eq!(std::fs::read(&out).unwrap(), before);

    // Boot the real headless server against the converted map and confirm revision match.
    let mut server = Command::new(SERVER)
        .args(["--map", "range", "--server", "127.0.0.1:0"])
        .current_dir(&dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn headless server");
    let line = await_line(&mut server, "map Range revision ", Duration::from_secs(10));
    let _ = server.kill();
    let _ = server.wait();
    let line = line.expect("server printed revision");
    assert!(
        line.contains(&rev),
        "server revision '{line}' did not match converter revision '{rev}'"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cli_reports_gr1_pending_with_nonzero_exit_and_supports_inspect() {
    let dir = temp_dir("gr1");
    let sample = dir.join("embassy.map");
    let env_companion = dir.join("embassy.env");
    std::fs::write(&sample, b"placeholder").unwrap();
    std::fs::write(&env_companion, b"placeholder").unwrap();

    let inspect = Command::new(CONVERTER)
        .args(["--input", sample.to_str().unwrap(), "--inspect"])
        .output()
        .expect("run --inspect");
    assert!(inspect.status.success());
    let out = String::from_utf8_lossy(&inspect.stdout);
    assert!(out.contains("Gr1Pending"), "{out}");
    assert!(out.contains("embassy.env"), "{out}");

    let convert = Command::new(CONVERTER)
        .args([
            "--input",
            sample.to_str().unwrap(),
            "--output",
            dir.join("out.map.json").to_str().unwrap(),
        ])
        .output()
        .expect("run convert on gr1 stub");
    assert!(!convert.status.success());
    let err = String::from_utf8_lossy(&convert.stderr);
    assert!(err.contains("pending user-supplied sample files"), "{err}");

    let _ = std::fs::remove_dir_all(&dir);
}
