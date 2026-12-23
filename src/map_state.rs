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
use std::time::Duration;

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

/// Re-checks a staged package only when its `current` link points at a new
/// package, so an unchanged upload is validated once.
#[derive(Default)]
pub struct Checker {
    seen: BTreeMap<String, (PathBuf, maps::PackageCheck)>,
}

impl Checker {
    pub fn refresh(
        &mut self,
        packages: &[(String, PathBuf)],
        read_scene: impl Fn(&Path, &str) -> std::io::Result<Vec<u8>>,
    ) -> Vec<Staged> {
        self.seen
            .retain(|slug, _| packages.iter().any(|(s, _)| s == slug));
        let mut out = Vec::new();
        for (slug, current) in packages.iter().take(MAX_STAGED) {
            let target = current.canonicalize().unwrap_or_else(|_| current.clone());
            let fresh = !matches!(self.seen.get(slug), Some((seen, _)) if *seen == target);
            if fresh {
                let check = maps::check_package(current, slug, &read_scene);
                match &check.verdict {
                    Ok(()) => println!("Staged map '{slug}' passed server checks"),
                    Err(e) => eprintln!("Staged map '{slug}' will not be activated: {e}"),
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

/// Publish the map report to `FC_MAP_STATE_FILE` every few seconds. The game
/// loop stores the active wire slot in `level` when an admin switches maps.
pub fn spawn(level: Arc<AtomicU8>) {
    let Some(path) = std::env::var_os("FC_MAP_STATE_FILE").map(PathBuf::from) else {
        return;
    };
    let spawned = std::thread::Builder::new()
        .name("map-state".into())
        .spawn(move || {
            let mut checker = Checker::default();
            let mut last = None;
            loop {
                let report = Report {
                    active: active(decode(level.load(Ordering::Relaxed))),
                    staged: checker.refresh(&maps::staged_packages(), crate::map_art::read_scene),
                };
                if last.as_ref() != Some(&report) {
                    if let Err(e) = write(&path, &report) {
                        println!("cannot publish map state: {e}");
                    }
                    last = Some(report);
                }
                std::thread::sleep(POLL);
            }
        });
    if let Err(e) = spawned {
        println!("cannot start map state reporter: {e}");
    }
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
