//! Reports which map the server is running and what it thinks of each staged
//! upload (#181). The lobby's announce companion forwards this file with
//! every heartbeat, so the lobby shows the revision that is actually active
//! and an uploader learns why a package was rejected before a restart.

use crate::sim::{Level, maps};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// The longest rejection reason the report carries.
pub const MAX_ERROR: usize = 300;
/// The most staged packages the report lists.
pub const MAX_STAGED: usize = 8;
const POLL: Duration = Duration::from_secs(5);

#[derive(Serialize, Debug, PartialEq)]
pub struct Active {
    pub slug: String,
    pub revision: String,
    /// `"uploaded"` or `"bundled"`.
    pub source: &'static str,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Staged {
    pub slug: String,
    pub revision: Option<String>,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Report {
    pub active: Option<Active>,
    pub staged: Vec<Staged>,
}

fn hex(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Keep a reason short, single-line and printable so it fits an HTTP header.
fn clean(reason: &str) -> String {
    let mut out: String = reason
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() || c == ' ' {
                c
            } else {
                ' '
            }
        })
        .collect();
    if out.len() > MAX_ERROR {
        out.truncate(MAX_ERROR - 3);
        out.push_str("...");
    }
    out
}

pub fn active(level: Level) -> Option<Active> {
    let revision = maps::revision(level).ok()?;
    Some(Active {
        slug: maps::active_slug(level),
        revision: hex(&revision),
        source: if maps::active_is_uploaded(level) {
            "uploaded"
        } else {
            "bundled"
        },
    })
}

pub fn staged(check: &maps::PackageCheck) -> Staged {
    Staged {
        slug: check.slug.clone(),
        revision: check.revision.as_ref().map(hex),
        ok: check.verdict.is_ok(),
        error: check.verdict.as_ref().err().map(|e| clean(e)),
    }
}

/// The lobby replaces a symlink atomically. Direct installs can also
/// complete or change in place without replacing that link.
#[derive(Default)]
pub struct Checker {
    last_full_scan: Option<Instant>,
    seen: BTreeMap<String, (PathBuf, maps::PackageCheck)>,
}

impl Checker {
    pub fn refresh(
        &mut self,
        packages: &[(String, PathBuf)],
        read_scene: impl Fn(&Path, &str) -> std::io::Result<Vec<u8>>,
    ) -> Vec<Staged> {
        // Recheck even unchanged links periodically for in-place replacements.
        let now = Instant::now();
        if self
            .last_full_scan
            .is_none_or(|at| now.duration_since(at) >= Duration::from_secs(300))
        {
            self.seen.clear();
            self.last_full_scan = Some(now);
        }
        self.seen
            .retain(|slug, _| packages.iter().any(|(s, _)| s == slug));
        let mut out = Vec::new();
        for (slug, current) in packages {
            let target = current.canonicalize().unwrap_or_else(|_| current.clone());
            let fresh = !matches!(self.seen.get(slug), Some((seen, check)) if *seen == target && check.verdict.is_ok());
            if fresh {
                let check = maps::check_package(current, slug, &read_scene);
                if self.seen.get(slug).is_none_or(|(_, old)| *old != check) {
                    match &check.verdict {
                        Ok(()) => println!("Staged map '{slug}' passed server checks"),
                        Err(e) => eprintln!("Staged map '{slug}' will not be activated: {e}"),
                    }
                }
                self.seen.insert(slug.clone(), (target, check));
            }
            out.push(staged(&self.seen[slug].1));
        }
        out
    }
}

/// Write `report` as one JSON line, replacing the file atomically.
pub fn write(path: &Path, report: &Report) -> std::io::Result<()> {
    let mut json = serde_json::to_vec(report).map_err(std::io::Error::other)?;
    json.push(b'\n');
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, json)?;
    std::fs::rename(tmp, path)
}

/// A rejected override hides the bundled name too: loading it would fail.
fn catalog(staged: &[Staged]) -> Vec<String> {
    let mut maps = maps::bundled_maps();
    for package in staged {
        if package.ok {
            maps.insert(package.slug.clone());
        } else {
            maps.remove(&package.slug);
        }
    }
    maps.into_iter().take(super::transport::MAX_MAPS).collect()
}

/// Validate off the simulation thread. The lobby report is optional and its
/// header limit does not apply to the list sent to players.
pub fn spawn(level: Arc<AtomicU8>) -> std::io::Result<mpsc::Receiver<Vec<String>>> {
    let path = std::env::var_os("FC_MAP_STATE_FILE").map(PathBuf::from);
    let (tx, rx) = mpsc::channel();
    if path.is_none() && std::env::var_os("FC_PACKAGES").is_none() {
        tx.send(catalog(&[])).unwrap();
        return Ok(rx);
    }
    std::thread::Builder::new()
        .name("map-state".into())
        .spawn(move || {
            let mut checker = Checker::default();
            let mut last = None;
            let mut sent = None;
            while Arc::strong_count(&level) > 1 {
                let mut staged =
                    checker.refresh(&maps::staged_packages(), crate::map_art::read_scene);
                let maps = catalog(&staged);
                if sent.as_ref() != Some(&maps) {
                    if tx.send(maps.clone()).is_err() {
                        return;
                    }
                    sent = Some(maps);
                }
                if let Some(path) = &path {
                    staged.truncate(MAX_STAGED);
                    let report = Report {
                        active: active(decode(level.load(Ordering::Relaxed))),
                        staged,
                    };
                    if last.as_ref() != Some(&report) {
                        match write(path, &report) {
                            Ok(()) => last = Some(report),
                            Err(e) => println!("cannot publish map state: {e}"),
                        }
                    }
                }
                std::thread::sleep(POLL);
            }
        })?;
    Ok(rx)
}

pub fn encode(level: Level) -> u8 {
    match level {
        Level::Range => 0,
        Level::Embassy => 1,
        Level::Castle => 2,
    }
}

fn decode(v: u8) -> Level {
    match v {
        0 => Level::Range,
        1 => Level::Embassy,
        _ => Level::Castle,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn catalog_is_distinct_honors_rejected_overrides_and_exceeds_report_limit() {
        let entry = |slug: String, ok| Staged {
            slug,
            revision: None,
            ok,
            error: None,
        };
        let mut staged = vec![entry("range".into(), true), entry("castle".into(), false)];
        staged.extend((0..=MAX_STAGED).map(|i| entry(format!("custom-{i}"), true)));
        let list = catalog(&staged);
        assert!(list.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(list.contains(&"range".to_string()));
        assert!(!list.contains(&"castle".to_string()));
        assert!(list.contains(&format!("custom-{MAX_STAGED}")));
    }

    #[test]
    fn reasons_fit_on_one_header_line() {
        assert_eq!(clean("bad\nspawn\t2 é"), "bad spawn 2  ");
        let long = clean(&"x".repeat(1000));
        assert_eq!(long.len(), MAX_ERROR);
        assert!(long.ends_with("..."));
    }

    #[test]
    fn the_report_is_the_json_the_lobby_reads() {
        let report = Report {
            active: Some(Active {
                slug: "castle".into(),
                revision: "ab".repeat(32),
                source: "bundled",
            }),
            staged: vec![
                Staged {
                    slug: "castle".into(),
                    revision: Some("cd".repeat(32)),
                    ok: false,
                    error: Some("spawn 2 at (1.0, 2.0) is blocked".into()),
                },
                Staged {
                    slug: "range".into(),
                    revision: None,
                    ok: true,
                    error: None,
                },
            ],
        };
        let dir = std::env::temp_dir().join(format!("fc-map-state-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("map");
        write(&path, &report).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            text,
            format!(
                "{{\"active\":{{\"slug\":\"castle\",\"revision\":\"{}\",\"source\":\"bundled\"}},\
                 \"staged\":[{{\"slug\":\"castle\",\"revision\":\"{}\",\"ok\":false,\
                 \"error\":\"spawn 2 at (1.0, 2.0) is blocked\"}},\
                 {{\"slug\":\"range\",\"revision\":null,\"ok\":true}}]}}\n",
                "ab".repeat(32),
                "cd".repeat(32)
            )
        );
        assert!(!path.with_extension("tmp").exists(), "written atomically");
    }

    #[cfg(unix)]
    #[test]
    fn a_staged_upload_is_checked_once_until_it_is_replaced() {
        let root = std::env::temp_dir().join(format!("fc-map-checker-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut map = maps::fixture(Level::Castle);
        map.visual_scene = Some("fc-scene.glb".into());
        let stage = |name: &str| {
            let folder = root.join("castle").join(name);
            std::fs::create_dir_all(folder.join("assets/maps")).unwrap();
            std::fs::write(
                folder.join("assets/maps/castle.map.json"),
                maps::to_bytes(&map),
            )
            .unwrap();
            let link = root.join("castle").join("current.link");
            std::os::unix::fs::symlink(name, &link).unwrap();
            std::fs::rename(link, root.join("castle/current")).unwrap();
        };
        let reads = Cell::new(0);
        let read = |_: &Path, _: &str| {
            reads.set(reads.get() + 1);
            Ok(Vec::new())
        };
        let packages = vec![("castle".to_owned(), root.join("castle/current"))];
        let mut checker = Checker::default();

        stage("package-a");
        let first = checker.refresh(&packages, read);
        assert_eq!(first.len(), 1);
        assert!(first[0].ok, "{:?}", first[0].error);
        assert_eq!(checker.refresh(&packages, read), first);
        assert_eq!(reads.get(), 1, "an unchanged upload is validated once");

        stage("package-b");
        checker.refresh(&packages, read);
        assert_eq!(reads.get(), 2, "a new upload is validated again");

        assert!(checker.refresh(&[], read).is_empty());
        assert!(checker.seen.is_empty(), "removed packages are forgotten");
    }
}
