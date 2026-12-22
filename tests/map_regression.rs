//! Fresh-process map regression.
//!
//! The in-process companion `modified_cover_on_disk_changes_shot_collision`
//! in `src/net.rs` proves the `MapFile → Range::ray` pipeline reflects
//! disk edits. This test proves the other half: a freshly launched
//! `first-contact --server` binary reads the on-disk JSON at startup —
//! no recompilation, no process-local caches surviving the launch — so
//! editing a cover on disk changes what the next server builds in memory.
//!
//! We prove this by comparing the "map Range revision <hash>" line the
//! server prints on startup against the SHA256 of the file bytes the
//! isolated working directory holds. Combined with the in-tree collision
//! test, a different revision proves the fresh process would build a
//! different collision mesh.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_first-contact");

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn sha256_short(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest: [u8; 32] = hasher.finalize().into();
    digest.iter().take(6).map(|b| format!("{b:02x}")).collect()
}

fn write_isolated_copy(tmp: &Path, edit: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
    let dir = tmp.join("assets/maps");
    std::fs::create_dir_all(&dir).expect("mkdir temp assets/maps");
    let source = repo_root().join("assets/maps/range.map.json");
    let bytes = std::fs::read(&source).expect("read real range map");
    let mut value: serde_json::Value = serde_json::from_slice(&bytes).expect("parse real map");
    edit(&mut value);
    let mut out = serde_json::to_vec_pretty(&value).expect("re-serialize");
    out.push(b'\n');
    std::fs::write(dir.join("range.map.json"), &out).expect("write isolated map");
    // Embassy is required by the lobby but not by --server --map range;
    // still, copy it so nothing in the test cwd ever shadows a real asset.
    let embassy = repo_root().join("assets/maps/embassy.map.json");
    if embassy.exists() {
        std::fs::copy(embassy, dir.join("embassy.map.json")).expect("stage embassy map");
    }
    out
}

fn spawn_server(cwd: &Path) -> Child {
    // Bind to an ephemeral port — two servers must not fight over the same
    // socket when tests run in parallel. --no-default-features is not
    // required: --server runs regardless of the client feature.
    Command::new(BIN)
        .args(["--map", "range", "--server", "127.0.0.1:0"])
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn server binary")
}

fn kill(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn await_line(child: &mut Child, needle: &str, timeout: Duration) -> Result<String, String> {
    let stdout = child.stdout.take().expect("piped stdout");
    let (tx, rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    if tx.send(line.clone()).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    let deadline = Instant::now() + timeout;
    let mut transcript = String::new();
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            drop(worker);
            return Err(format!(
                "timed out waiting for {needle:?}; saw:\n{transcript}"
            ));
        }
        match rx.recv_timeout(remaining) {
            Ok(line) => {
                transcript.push_str(&line);
                if line.contains(needle) {
                    return Ok(line.trim_end().to_owned());
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                return Err(format!(
                    "timed out waiting for {needle:?}; saw:\n{transcript}"
                ));
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(format!(
                    "server exited before {needle:?}; saw:\n{transcript}"
                ));
            }
        }
    }
}

fn tmp_dir(label: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!(
        "first-contact-map-regression-{label}-{}-{}",
        std::process::id(),
        Instant::now().elapsed().as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).expect("tmp dir");
    base
}

#[test]
fn fresh_server_reads_cover_edit_from_disk_without_recompilation() {
    // Baseline: unmodified copy → server should log the revision we see
    // when hashing those exact bytes.
    let base_dir = tmp_dir("baseline");
    let base_bytes = write_isolated_copy(&base_dir, |_| {});
    let expected_base = sha256_short(&base_bytes);
    let mut base_child = spawn_server(&base_dir);
    let base_line = match await_line(
        &mut base_child,
        "map Range revision",
        Duration::from_secs(20),
    ) {
        Ok(line) => line,
        Err(e) => {
            kill(base_child);
            let _ = std::fs::remove_dir_all(&base_dir);
            panic!("{e}");
        }
    };
    kill(base_child);
    assert!(
        base_line.contains(&expected_base),
        "baseline server revision {base_line:?} does not include expected {expected_base}"
    );
    let _ = std::fs::remove_dir_all(&base_dir);

    // Edit: move the lane-10 target board 20m in X. A fresh server
    // process, compiled against the untouched Rust sources, must hash
    // and announce the new bytes — proving no cached map survived from
    // the earlier process and that the file on disk drives the build.
    let edit_dir = tmp_dir("shifted");
    let edited_bytes = write_isolated_copy(&edit_dir, |value| {
        let solids = value
            .get_mut("solids")
            .and_then(|v| v.as_array_mut())
            .expect("solids array");
        let idx = solids
            .iter()
            .position(|s| {
                s.get("name").and_then(|n| n.as_str()) == Some("board")
                    && s.get("pos").and_then(|p| p.as_array()).is_some_and(|p| {
                        p[0].as_f64().unwrap_or(1.).abs() < 0.1
                            && (p[2].as_f64().unwrap_or(0.) + 10.).abs() < 0.1
                    })
            })
            .expect("lane 10 board in isolated copy");
        let pos = solids[idx]
            .get_mut("pos")
            .and_then(|v| v.as_array_mut())
            .unwrap();
        let x = pos[0].as_f64().unwrap_or(0.) + 20.;
        pos[0] = serde_json::json!(x);
    });
    let expected_edit = sha256_short(&edited_bytes);
    assert_ne!(
        expected_base, expected_edit,
        "edit did not change the SHA256 — the test would not prove anything"
    );
    let mut edit_child = spawn_server(&edit_dir);
    let edit_line = match await_line(
        &mut edit_child,
        "map Range revision",
        Duration::from_secs(20),
    ) {
        Ok(line) => line,
        Err(e) => {
            kill(edit_child);
            let _ = std::fs::remove_dir_all(&edit_dir);
            panic!("{e}");
        }
    };
    kill(edit_child);
    assert!(
        edit_line.contains(&expected_edit),
        "shifted-cover server revision {edit_line:?} does not include expected {expected_edit}"
    );
    assert!(
        !edit_line.contains(&expected_base),
        "shifted-cover server announced the baseline revision — the fresh process read a cached map, not disk"
    );
    let _ = std::fs::remove_dir_all(&edit_dir);
}

#[test]
fn fresh_server_refuses_missing_map_with_actionable_error() {
    // No assets/maps/<...>.map.json in the cwd. The server must print a
    // recovery hint instead of crashing silently or spewing a backtrace.
    let dir = tmp_dir("missing");
    let mut child = Command::new(BIN)
        .args(["--map", "range", "--server", "127.0.0.1:0"])
        .current_dir(&dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn server with no maps");
    let status = child.wait().expect("server should exit, not hang");
    let mut stderr = String::new();
    use std::io::Read;
    if let Some(mut handle) = child.stderr.take() {
        let _ = handle.read_to_string(&mut stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        !status.success(),
        "missing-map server must not report success"
    );
    assert!(
        stderr.contains("assets/maps/range.map.json") || stderr.contains("--update-assets"),
        "missing-map error must point at the install problem; got: {stderr}"
    );
}
