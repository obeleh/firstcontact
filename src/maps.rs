//! Versioned map files for runtime loading.
//!
//! Each map ships as `assets/maps/<id>.map.json`. The JSON captures the
//! player spawns, the gameplay-affecting solids (ordered) and the scenery
//! placements the renderer consumes. The parsed data is cached per
//! `Level` together with the exact bytes that produced it, so
//! `parsed()`, `bytes()` and `revision()` cannot drift even if the file
//! on disk is replaced after first load.
//!
//! `Level::revision` returns the SHA256 of the cached bytes. The server
//! and client compare those hashes on handshake, and the server serves
//! exactly the same cached bytes via `bytes()`, so a matching revision
//! guarantees a matching layout, spawn table and byte stream.

use crate::sim::{Level, Range, Solid};
use avian3d::prelude::Collider;
use bevy::math::{Quat, Vec3};
use bevy::transform::components::Transform;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io;
use std::path::PathBuf;
use std::sync::OnceLock;

pub const SCHEMA: u32 = 2;
pub const SPAWN_SLOTS: usize = 4;

// --- Hard limits applied to every parsed MapFile ----------------------
//
// These bound the resources an attacker can force us to allocate when a
// server pushes a map we have not yet seen, and the geometric ranges we
// will accept for positions, sizes, rotations and scales. The two
// shipped maps (`range` and `embassy`) both fit comfortably within these
// limits; the parity test exercises the shipped files to prove it.
pub const MAX_SOLIDS: usize = 2_048;
pub const MAX_SCENERY: usize = 4_096;
/// Maximum absolute value of any position component. Embassy is
/// 104 × 102 m and Range is ~190 m end-to-end; 2 km is generous.
pub const MAX_COORD: f32 = 2_000.0;
/// Maximum absolute value of any spawn pos component (same plane as
/// solids).
pub const MAX_SPAWN_COORD: f32 = 2_000.0;
/// Yaw is wrapped at render time but we still refuse non-finite or
/// absurdly large values so transforms stay well-defined.
pub const MAX_YAW: f32 = 1_000.0;
/// Solid half-extents feed an Avian cuboid collider; the biggest walls
/// in the embassy are ~100 m, so 1 km per side is the ceiling here.
pub const MIN_SIZE: f32 = 1.0e-3;
pub const MAX_SIZE: f32 = 1_000.0;
/// Scenery scale is applied to the renderer mesh only. Shipped values
/// sit between 0.3 and 4, so [0.001, 100] is generous without inviting
/// pathological GPU work.
pub const MIN_SCALE: f32 = 1.0e-3;
pub const MAX_SCALE: f32 = 100.0;
/// Quaternions must stay near unit length so Avian / Bevy transforms do
/// not multiply positions by wild factors. 1e-3 allows for JSON round-
/// trip loss on legitimate unit quats.
pub const QUAT_NORM_TOL: f32 = 1.0e-3;

#[derive(Serialize, Deserialize, PartialEq, Debug)]
pub struct MapFile {
    pub schema: u32,
    pub id: String,
    pub spawns: Vec<SpawnData>,
    pub solids: Vec<SolidData>,
    pub scenery: Vec<SceneryData>,
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct SpawnData {
    /// Feet position on the ground plane, `(x, z)`.
    pub pos: [f32; 2],
    /// Facing yaw in radians.
    pub yaw: f32,
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct SolidData {
    pub name: String,
    pub pos: [f32; 3],
    pub rot: [f32; 4],
    pub size: [f32; 3],
    pub color: u32,
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct SceneryData {
    pub name: String,
    pub pos: [f32; 3],
    pub rot: [f32; 4],
    pub scale: [f32; 3],
}

pub fn id(level: Level) -> &'static str {
    match level {
        Level::Range => "range",
        Level::Embassy => "embassy",
    }
}

pub fn path(level: Level) -> PathBuf {
    PathBuf::from(format!("assets/maps/{}.map.json", id(level)))
}

/// Closed vocabulary for solid names. A map that uses an unknown name,
/// or uses a scenery-only name like `"fir"` as a solid, fails validation
/// rather than leaking a fresh `&'static str`.
fn intern_solid(name: &str) -> Option<&'static str> {
    Some(match name {
        "ground" => "ground",
        "backstop" => "backstop",
        "board" => "board",
        "post" => "post",
        "wall" => "wall",
        "brick" => "brick",
        "lintel" => "lintel",
        "crawlspace" => "crawlspace",
        "bank" => "bank",
        "platform" => "platform",
        "wood" => "wood",
        "trunk" => "trunk",
        "siding" => "siding",
        "roof" => "roof",
        "timber" => "timber",
        "beam" => "beam",
        "gable" => "gable",
        "ridge" => "ridge",
        "threshold" => "threshold",
        "step" => "step",
        "moving plate" => "moving plate",
        "rail" => "rail",
        "rail support" => "rail support",
        "metal" => "metal",
        "asphalt" => "asphalt",
        "stone" => "stone",
        "glass" => "glass",
        _ => return None,
    })
}

/// Closed vocabulary for scenery names (renderer-only placements).
fn intern_scenery(name: &str) -> Option<&'static str> {
    Some(match name {
        "fir" => "fir",
        "shrub" => "shrub",
        "grass" => "grass",
        "rock" => "rock",
        _ => return None,
    })
}

fn invalid<E: Into<Box<dyn std::error::Error + Send + Sync>>>(msg: E) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

fn check_coord(kind: &str, i: usize, name: &str, v: f32, limit: f32) -> io::Result<()> {
    if !v.is_finite() || v.abs() > limit {
        return Err(invalid(format!(
            "{kind} {i} '{name}' coordinate {v} outside [{min}, {max}]",
            min = -limit,
            max = limit
        )));
    }
    Ok(())
}

fn check_quat(kind: &str, i: usize, name: &str, rot: [f32; 4]) -> io::Result<()> {
    if !rot.iter().all(|v| v.is_finite()) {
        return Err(invalid(format!(
            "{kind} {i} '{name}' has non-finite rotation"
        )));
    }
    let norm_sq: f32 = rot.iter().map(|v| v * v).sum();
    if (norm_sq - 1.0).abs() > QUAT_NORM_TOL {
        return Err(invalid(format!(
            "{kind} {i} '{name}' rotation not unit length (|q|^2 = {norm_sq})"
        )));
    }
    Ok(())
}

impl MapFile {
    pub fn validate(&self, level: Level) -> io::Result<()> {
        if self.schema != SCHEMA {
            return Err(invalid(format!(
                "map schema {} is not supported (expected {})",
                self.schema, SCHEMA
            )));
        }
        if self.id != id(level) {
            return Err(invalid(format!(
                "map id '{}' does not match requested level {:?}",
                self.id, level
            )));
        }
        if self.spawns.len() != SPAWN_SLOTS {
            return Err(invalid(format!(
                "map '{}' has {} spawns, expected {}",
                self.id,
                self.spawns.len(),
                SPAWN_SLOTS
            )));
        }
        if self.solids.len() > MAX_SOLIDS {
            return Err(invalid(format!(
                "map '{}' has {} solids, exceeds MAX_SOLIDS={MAX_SOLIDS}",
                self.id,
                self.solids.len()
            )));
        }
        if self.scenery.len() > MAX_SCENERY {
            return Err(invalid(format!(
                "map '{}' has {} scenery, exceeds MAX_SCENERY={MAX_SCENERY}",
                self.id,
                self.scenery.len()
            )));
        }
        for (i, s) in self.spawns.iter().enumerate() {
            if !s.yaw.is_finite() || s.yaw.abs() > MAX_YAW {
                return Err(invalid(format!(
                    "spawn {i} has out-of-range yaw {} (|yaw| must be < {MAX_YAW})",
                    s.yaw
                )));
            }
            for (axis, v) in ["x", "z"].iter().zip(s.pos.iter()) {
                if !v.is_finite() || v.abs() > MAX_SPAWN_COORD {
                    return Err(invalid(format!(
                        "spawn {i} {axis}={v} outside ±{MAX_SPAWN_COORD}"
                    )));
                }
            }
        }
        for (i, s) in self.solids.iter().enumerate() {
            if intern_solid(&s.name).is_none() {
                return Err(invalid(format!(
                    "solid {i} uses unknown or non-solid name '{}'",
                    s.name
                )));
            }
            for v in s.pos.iter() {
                check_coord("solid", i, &s.name, *v, MAX_COORD)?;
            }
            for v in s.size.iter() {
                if !v.is_finite() || *v < MIN_SIZE || *v > MAX_SIZE {
                    return Err(invalid(format!(
                        "solid {i} '{}' size {v} outside [{MIN_SIZE}, {MAX_SIZE}]",
                        s.name
                    )));
                }
            }
            check_quat("solid", i, &s.name, s.rot)?;
        }
        for (i, p) in self.scenery.iter().enumerate() {
            if intern_scenery(&p.name).is_none() {
                return Err(invalid(format!(
                    "scenery {i} uses unknown or non-scenery name '{}'",
                    p.name
                )));
            }
            for v in p.pos.iter() {
                check_coord("scenery", i, &p.name, *v, MAX_COORD)?;
            }
            for v in p.scale.iter() {
                if !v.is_finite() || *v < MIN_SCALE || *v > MAX_SCALE {
                    return Err(invalid(format!(
                        "scenery {i} '{}' scale {v} outside [{MIN_SCALE}, {MAX_SCALE}]",
                        p.name
                    )));
                }
            }
            check_quat("scenery", i, &p.name, p.rot)?;
        }
        Ok(())
    }

    pub fn to_range(&self, level: Level) -> io::Result<Range> {
        self.validate(level)?;
        let mut range = Range::default();
        range.3 = level;
        for s in &self.solids {
            let name = intern_solid(&s.name).unwrap();
            let pose = Transform {
                translation: Vec3::from_array(s.pos),
                rotation: Quat::from_array(s.rot),
                scale: Vec3::ONE,
            };
            let size = Vec3::from_array(s.size);
            range.0.push(Solid {
                name,
                pose,
                size,
                color: s.color,
                collider: Collider::cuboid(size.x, size.y, size.z),
            });
        }
        for p in &self.scenery {
            let name = intern_scenery(&p.name).unwrap();
            let t = Transform {
                translation: Vec3::from_array(p.pos),
                rotation: Quat::from_array(p.rot),
                scale: Vec3::from_array(p.scale),
            };
            range.1.push((name, t));
        }
        Ok(range)
    }
}

/// Canonical bytes used when writing a map file. Pretty JSON keeps the
/// files diff-friendly; the SHA256 revision just hashes whatever those
/// bytes are, so any deterministic byte stream is acceptable.
#[cfg(test)]
pub fn to_bytes(file: &MapFile) -> Vec<u8> {
    let mut out = serde_json::to_vec_pretty(file).expect("serialize map file");
    out.push(b'\n');
    out
}

/// The exact bytes that produced the cached parsed `MapFile`, held so
/// `revision()` and the server's map-push can never disagree with what
/// `parsed()` turned into a `Range`.
struct Cached {
    bytes: Vec<u8>,
    map: MapFile,
}

fn cell(level: Level) -> &'static OnceLock<Cached> {
    match level {
        Level::Range => {
            static CELL: OnceLock<Cached> = OnceLock::new();
            &CELL
        }
        Level::Embassy => {
            static CELL: OnceLock<Cached> = OnceLock::new();
            &CELL
        }
    }
}

fn cached(level: Level) -> io::Result<&'static Cached> {
    cached_with(cell(level), || load_fresh(level))
}

/// Core of the per-level cache. Only successful loads are stored, so a
/// transient I/O error on the first call (asset tree still being
/// written, filesystem hiccup, race with a concurrent agent) does not
/// poison the cell for the rest of the process. Successful loads remain
/// immutable `&'static` snapshots, and a lost race between two
/// concurrent initializers resolves to whichever `Cached` won `set()` —
/// both callers observe the same value going forward.
fn cached_with<F>(cell: &'static OnceLock<Cached>, load: F) -> io::Result<&'static Cached>
where
    F: FnOnce() -> io::Result<Cached>,
{
    if let Some(c) = cell.get() {
        return Ok(c);
    }
    let fresh = load()?;
    let _ = cell.set(fresh);
    Ok(cell
        .get()
        .expect("cell populated by set() above or a racing initializer"))
}

fn load_fresh(level: Level) -> io::Result<Cached> {
    let path = path(level);
    let bytes = std::fs::read(&path)
        .map_err(|e| io::Error::new(e.kind(), format!("cannot read {}: {e}", path.display())))?;
    let map: MapFile = serde_json::from_slice(&bytes)
        .map_err(|e| invalid(format!("cannot parse {}: {e}", path.display())))?;
    map.validate(level)?;
    Ok(Cached { bytes, map })
}

fn parsed(level: Level) -> io::Result<&'static MapFile> {
    cached(level).map(|c| &c.map)
}

/// SHA256 of the cached map bytes — i.e. the exact bytes that the parsed
/// `MapFile` was built from. Reading the file from disk a second time
/// cannot change this value for the lifetime of the process, so the
/// server's handshake hash, `bytes()` payload and `load()` layout stay
/// in lock-step.
pub fn revision(level: Level) -> io::Result<[u8; 32]> {
    let bytes = bytes(level)?;
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    Ok(hasher.finalize().into())
}

/// Borrow the cached original map bytes. The server sends this exact
/// slice so a client hashing the payload gets the same `revision()`
/// value the server published — no re-serialization in the middle.
pub fn bytes(level: Level) -> io::Result<&'static [u8]> {
    cached(level).map(|c| c.bytes.as_slice())
}

/// Build a `Range` from the cached parsed data. The MapFile itself is
/// loaded at most once per process; each call allocates fresh colliders.
pub fn load(level: Level) -> io::Result<Range> {
    parsed(level)?.to_range(level)
}

/// Read a validated spawn from the cached map. Returns `(x, z, yaw)`
/// matching the shape `Level::spawn` consumes.
pub fn spawn(level: Level, slot: usize) -> io::Result<(f32, f32, f32)> {
    let file = parsed(level)?;
    let s = file.spawns.get(slot).ok_or_else(|| {
        invalid(format!(
            "spawn slot {slot} out of range for '{}' ({} spawns)",
            file.id,
            file.spawns.len()
        ))
    })?;
    Ok((s.pos[0], s.pos[1], s.yaw))
}

// --- test-only builders from the Rust baseline ---
//
// The on-disk JSON is the runtime source of truth. The Rust builders in
// `sim::Range::layout`, `crate::embassy::layout`, `sim::RANGE_SPAWNS`
// and `crate::embassy::SPAWNS` remain as test-only baselines so the
// parity tests can prove the JSON matches what the game was built from.
#[cfg(test)]
impl MapFile {
    pub fn from_rust(level: Level) -> Self {
        let (range, spawns) = rust_baseline(level);
        Self::from_parts(level, &range, &spawns)
    }

    pub fn from_parts(level: Level, range: &Range, spawns: &[(f32, f32, f32)]) -> Self {
        let solids = range
            .0
            .iter()
            .map(|s| SolidData {
                name: s.name.to_string(),
                pos: s.pose.translation.to_array(),
                rot: s.pose.rotation.to_array(),
                size: s.size.to_array(),
                color: s.color,
            })
            .collect();
        let scenery = range
            .1
            .iter()
            .map(|(name, t)| SceneryData {
                name: (*name).to_string(),
                pos: t.translation.to_array(),
                rot: t.rotation.to_array(),
                scale: t.scale.to_array(),
            })
            .collect();
        let spawns = spawns
            .iter()
            .map(|&(x, z, yaw)| SpawnData { pos: [x, z], yaw })
            .collect();
        Self {
            schema: SCHEMA,
            id: id(level).to_string(),
            spawns,
            solids,
            scenery,
        }
    }
}

#[cfg(test)]
pub(crate) fn rust_baseline(level: Level) -> (Range, Vec<(f32, f32, f32)>) {
    match level {
        Level::Range => (Range::layout(), crate::sim::RANGE_SPAWNS.to_vec()),
        Level::Embassy => {
            let mut range = crate::embassy::layout();
            range.3 = Level::Embassy;
            (range, crate::embassy::SPAWNS.to_vec())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_eq_v3(a: Vec3, b: Vec3, tol: f32) -> bool {
        (a - b).abs().max_element() <= tol
    }

    fn approx_eq_q(a: Quat, b: Quat, tol: f32) -> bool {
        (a.x - b.x)
            .abs()
            .max((a.y - b.y).abs())
            .max((a.z - b.z).abs())
            .max((a.w - b.w).abs())
            <= tol
            || (a.x + b.x)
                .abs()
                .max((a.y + b.y).abs())
                .max((a.z + b.z).abs())
                .max((a.w + b.w).abs())
                <= tol
    }

    #[test]
    fn export_round_trip_range() {
        let (rust, rust_spawns) = rust_baseline(Level::Range);
        let file = MapFile::from_rust(Level::Range);
        file.validate(Level::Range).expect("rust Range validates");
        let bytes = to_bytes(&file);
        let parsed: MapFile = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(file, parsed);
        let rebuilt = parsed.to_range(Level::Range).unwrap();
        assert_eq!(rebuilt.0.len(), rust.0.len());
        assert_eq!(rebuilt.1.len(), rust.1.len());
        assert_eq!(rebuilt.3, Level::Range);
        for (a, b) in rebuilt.0.iter().zip(rust.0.iter()) {
            assert_eq!(a.name, b.name);
            assert_eq!(a.color, b.color);
            assert!(approx_eq_v3(a.pose.translation, b.pose.translation, 1e-5));
            assert!(approx_eq_v3(a.size, b.size, 1e-5));
            assert!(approx_eq_q(a.pose.rotation, b.pose.rotation, 1e-5));
        }
        for ((an, at), (bn, bt)) in rebuilt.1.iter().zip(rust.1.iter()) {
            assert_eq!(an, bn);
            assert!(approx_eq_v3(at.translation, bt.translation, 1e-5));
            assert!(approx_eq_v3(at.scale, bt.scale, 1e-5));
            assert!(approx_eq_q(at.rotation, bt.rotation, 1e-5));
        }
        assert_eq!(parsed.spawns.len(), rust_spawns.len());
        for (a, &(x, z, yaw)) in parsed.spawns.iter().zip(rust_spawns.iter()) {
            assert!((a.pos[0] - x).abs() <= 1e-5);
            assert!((a.pos[1] - z).abs() <= 1e-5);
            assert!((a.yaw - yaw).abs() <= 1e-5);
        }
    }

    #[test]
    fn export_round_trip_embassy() {
        let (rust, rust_spawns) = rust_baseline(Level::Embassy);
        let file = MapFile::from_rust(Level::Embassy);
        file.validate(Level::Embassy)
            .expect("rust Embassy validates");
        let rebuilt = file.to_range(Level::Embassy).unwrap();
        assert_eq!(rebuilt.0.len(), rust.0.len());
        assert_eq!(rebuilt.1.len(), rust.1.len());
        assert_eq!(rebuilt.3, Level::Embassy);
        for (a, b) in rebuilt.0.iter().zip(rust.0.iter()) {
            assert_eq!(a.name, b.name, "solid name mismatch");
            assert_eq!(a.color, b.color);
        }
        assert_eq!(file.spawns.len(), rust_spawns.len());
        for (a, &(x, z, yaw)) in file.spawns.iter().zip(rust_spawns.iter()) {
            assert!((a.pos[0] - x).abs() <= 1e-5);
            assert!((a.pos[1] - z).abs() <= 1e-5);
            assert!((a.yaw - yaw).abs() <= 1e-5);
        }
    }

    #[test]
    fn validation_rejects_wrong_schema_and_id() {
        let mut rust = MapFile::from_rust(Level::Range);
        rust.schema = 99;
        assert!(rust.validate(Level::Range).is_err());
        let mut rust = MapFile::from_rust(Level::Range);
        rust.id = "embassy".into();
        assert!(rust.validate(Level::Range).is_err());
    }

    #[test]
    fn validation_rejects_unknown_name() {
        let mut rust = MapFile::from_rust(Level::Range);
        rust.solids[0].name = "weird".into();
        assert!(rust.validate(Level::Range).is_err());
        let mut rust = MapFile::from_rust(Level::Range);
        rust.scenery[0].name = "weirder".into();
        assert!(rust.validate(Level::Range).is_err());
    }

    #[test]
    fn validation_rejects_missing_or_non_finite_spawns() {
        let mut rust = MapFile::from_rust(Level::Range);
        rust.spawns.pop();
        assert!(rust.validate(Level::Range).is_err());
        let mut rust = MapFile::from_rust(Level::Range);
        rust.spawns[0].yaw = f32::NAN;
        assert!(rust.validate(Level::Range).is_err());
    }

    #[test]
    fn disk_matches_rust_build_for_both_levels() {
        for level in [Level::Range, Level::Embassy] {
            let (rust, rust_spawns) = rust_baseline(level);
            let p = path(level);
            if !p.exists() {
                panic!(
                    "missing {}. Run: cargo test --offline -- --ignored export_maps_to_disk",
                    p.display()
                );
            }
            let disk = load(level).expect("load from disk");
            assert_eq!(disk.0.len(), rust.0.len(), "solid count {level:?}");
            assert_eq!(disk.1.len(), rust.1.len(), "scenery count {level:?}");
            for (i, (a, b)) in disk.0.iter().zip(rust.0.iter()).enumerate() {
                assert_eq!(a.name, b.name, "solid {i} name {level:?}");
                assert_eq!(a.color, b.color, "solid {i} color {level:?}");
                assert!(
                    approx_eq_v3(a.pose.translation, b.pose.translation, 1e-4),
                    "solid {i} pos"
                );
                assert!(approx_eq_v3(a.size, b.size, 1e-4), "solid {i} size");
                assert!(
                    approx_eq_q(a.pose.rotation, b.pose.rotation, 1e-4),
                    "solid {i} rot"
                );
            }
            assert_eq!(disk.3, level);
            for (slot, &(x, z, yaw)) in rust_spawns.iter().enumerate() {
                let got = spawn(level, slot).expect("disk spawn");
                assert!((got.0 - x).abs() < 1e-4, "spawn {slot} x {level:?}");
                assert!((got.1 - z).abs() < 1e-4, "spawn {slot} z {level:?}");
                assert!((got.2 - yaw).abs() < 1e-4, "spawn {slot} yaw {level:?}");
            }
        }
    }

    #[test]
    fn revision_is_stable_sha256_of_bytes() {
        for level in [Level::Range, Level::Embassy] {
            let p = path(level);
            if !p.exists() {
                continue;
            }
            let bytes = std::fs::read(&p).unwrap();
            let mut hasher = Sha256::new();
            hasher.update(&bytes);
            let expected: [u8; 32] = hasher.finalize().into();
            assert_eq!(revision(level).unwrap(), expected);
            assert_eq!(level.revision().unwrap(), expected);
        }
    }

    #[test]
    fn revision_matches_bytes_that_produced_loaded_contents() {
        // The handshake contract: both sides hash the exact bytes they
        // parsed. Re-serializing what we parsed must match the bytes on
        // disk, so revision cannot drift from the live layout.
        for level in [Level::Range, Level::Embassy] {
            let p = path(level);
            if !p.exists() {
                continue;
            }
            let bytes = std::fs::read(&p).unwrap();
            let parsed_file: MapFile = serde_json::from_slice(&bytes).unwrap();
            parsed_file.validate(level).unwrap();
            let re_serialized = to_bytes(&parsed_file);
            assert_eq!(bytes, re_serialized, "{} not canonical", p.display());
        }
    }

    /// Run once with `cargo test --offline -- --ignored export_maps_to_disk`
    /// to regenerate the JSON files from the Rust builders. The parity
    /// test above will then confirm the bytes on disk still match.
    #[test]
    #[ignore]
    fn export_maps_to_disk() {
        std::fs::create_dir_all("assets/maps").unwrap();
        for level in [Level::Range, Level::Embassy] {
            let file = MapFile::from_rust(level);
            file.validate(level).unwrap();
            let bytes = to_bytes(&file);
            std::fs::write(path(level), bytes).unwrap();
        }
    }

    // --- Hardened-validator tests ------------------------------------
    //
    // These exercise the bounds added to `validate` so the server cannot
    // trust an untrusted map payload. Each case starts from the Rust
    // baseline (which is known to validate) and mutates a single field.

    #[test]
    fn validation_rejects_swapped_name_types() {
        // Scenery name used in solids.
        let mut rust = MapFile::from_rust(Level::Range);
        rust.solids[0].name = "fir".into();
        let err = rust.validate(Level::Range).unwrap_err();
        assert!(
            err.to_string().contains("non-solid"),
            "unexpected error: {err}"
        );
        // Solid name used in scenery.
        let mut rust = MapFile::from_rust(Level::Range);
        rust.scenery[0].name = "brick".into();
        let err = rust.validate(Level::Range).unwrap_err();
        assert!(
            err.to_string().contains("non-scenery"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn validation_rejects_oversize_counts() {
        let mut rust = MapFile::from_rust(Level::Range);
        rust.solids = (0..MAX_SOLIDS + 1)
            .map(|_| SolidData {
                name: "wall".into(),
                pos: [0.0, 0.0, 0.0],
                rot: [0.0, 0.0, 0.0, 1.0],
                size: [1.0, 1.0, 1.0],
                color: 0,
            })
            .collect();
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = MapFile::from_rust(Level::Range);
        rust.scenery = (0..MAX_SCENERY + 1)
            .map(|_| SceneryData {
                name: "grass".into(),
                pos: [0.0, 0.0, 0.0],
                rot: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
            })
            .collect();
        assert!(rust.validate(Level::Range).is_err());
    }

    #[test]
    fn validation_rejects_out_of_range_positions_and_sizes() {
        let mut rust = MapFile::from_rust(Level::Range);
        rust.solids[0].pos[0] = MAX_COORD * 2.0;
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = MapFile::from_rust(Level::Range);
        rust.solids[0].pos[1] = f32::INFINITY;
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = MapFile::from_rust(Level::Range);
        rust.solids[0].size[2] = MAX_SIZE * 10.0;
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = MapFile::from_rust(Level::Range);
        rust.solids[0].size[0] = 0.0;
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = MapFile::from_rust(Level::Range);
        rust.solids[0].size[0] = -1.0;
        assert!(rust.validate(Level::Range).is_err());
    }

    #[test]
    fn validation_rejects_bad_scenery_scale_and_pos() {
        let mut rust = MapFile::from_rust(Level::Range);
        rust.scenery[0].scale[0] = MAX_SCALE * 10.0;
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = MapFile::from_rust(Level::Range);
        rust.scenery[0].scale[1] = 0.0;
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = MapFile::from_rust(Level::Range);
        rust.scenery[0].scale[2] = f32::NAN;
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = MapFile::from_rust(Level::Range);
        rust.scenery[0].pos[2] = -MAX_COORD * 2.0;
        assert!(rust.validate(Level::Range).is_err());
    }

    #[test]
    fn validation_rejects_non_unit_quat() {
        let mut rust = MapFile::from_rust(Level::Range);
        rust.solids[0].rot = [2.0, 0.0, 0.0, 0.0];
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = MapFile::from_rust(Level::Range);
        rust.solids[0].rot = [0.0, 0.0, 0.0, 0.0];
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = MapFile::from_rust(Level::Range);
        rust.scenery[0].rot = [1.0, 1.0, 1.0, 1.0];
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = MapFile::from_rust(Level::Range);
        rust.scenery[0].rot = [f32::NAN, 0.0, 0.0, 1.0];
        assert!(rust.validate(Level::Range).is_err());

        // A legitimate rotation around Y stays within tolerance.
        let mut rust = MapFile::from_rust(Level::Range);
        let q = Quat::from_rotation_y(0.5);
        rust.solids[0].rot = q.to_array();
        rust.validate(Level::Range).expect("unit quat is accepted");
    }

    #[test]
    fn validation_rejects_bad_spawns() {
        let mut rust = MapFile::from_rust(Level::Range);
        rust.spawns[0].pos[0] = MAX_SPAWN_COORD * 2.0;
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = MapFile::from_rust(Level::Range);
        rust.spawns[0].yaw = MAX_YAW * 10.0;
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = MapFile::from_rust(Level::Range);
        rust.spawns[0].yaw = f32::INFINITY;
        assert!(rust.validate(Level::Range).is_err());
    }

    #[test]
    fn shipped_maps_pass_hardened_validator() {
        // Prove the tightened bounds never reject the real maps.
        for level in [Level::Range, Level::Embassy] {
            let p = path(level);
            if !p.exists() {
                continue;
            }
            let bytes = std::fs::read(&p).unwrap();
            let file: MapFile = serde_json::from_slice(&bytes).unwrap();
            file.validate(level)
                .unwrap_or_else(|e| panic!("{level:?} fails hardened validator: {e}"));
        }
    }

    // --- Byte-cache / revision drift tests ---------------------------

    #[test]
    fn bytes_returns_the_exact_cached_payload() {
        // The server pushes `bytes(level)` to the client; the client
        // verifies with sha256(bytes) == revision(level). That contract
        // is this test.
        for level in [Level::Range, Level::Embassy] {
            let p = path(level);
            if !p.exists() {
                continue;
            }
            let b = bytes(level).expect("cached bytes");
            let mut hasher = Sha256::new();
            hasher.update(b);
            let hashed: [u8; 32] = hasher.finalize().into();
            assert_eq!(
                hashed,
                revision(level).unwrap(),
                "revision must hash exactly bytes() for {level:?}"
            );
            // And `parsed()` must come from those same bytes.
            let fresh: MapFile = serde_json::from_slice(b).unwrap();
            assert_eq!(&fresh, parsed(level).unwrap());
        }
    }

    #[test]
    fn transient_load_failure_is_not_cached_permanently() {
        // Regression: previously `cached()` stored
        // `OnceLock<io::Result<Cached>>`, so the first `Err` was
        // memoised and every later caller got the stale failure even
        // after the map file was readable. We now only cache `Cached`
        // on success; failures must leave the cell untouched so the
        // next caller retries.
        use std::cell::Cell;
        use std::sync::OnceLock;

        let cell: &'static OnceLock<Cached> = Box::leak(Box::new(OnceLock::new()));
        let attempts = Cell::new(0u32);

        let err1 = match cached_with(cell, || {
            attempts.set(attempts.get() + 1);
            Err(io::Error::new(io::ErrorKind::NotFound, "first attempt"))
        }) {
            Err(e) => e,
            Ok(_) => panic!("first attempt must surface the transient error"),
        };
        assert_eq!(err1.kind(), io::ErrorKind::NotFound);
        assert_eq!(attempts.get(), 1);
        assert!(cell.get().is_none(), "failed load must not populate cell");

        let err2 = match cached_with(cell, || {
            attempts.set(attempts.get() + 1);
            Err(io::Error::new(io::ErrorKind::Interrupted, "still flaky"))
        }) {
            Err(e) => e,
            Ok(_) => panic!("second attempt is also a fresh error"),
        };
        assert_eq!(err2.kind(), io::ErrorKind::Interrupted);
        assert_eq!(attempts.get(), 2, "second call must re-invoke the loader");

        let good_map = MapFile::from_rust(Level::Range);
        let good_bytes = to_bytes(&good_map);
        let got = match cached_with(cell, || {
            attempts.set(attempts.get() + 1);
            Ok(Cached {
                bytes: good_bytes.clone(),
                map: MapFile::from_rust(Level::Range),
            })
        }) {
            Ok(c) => c,
            Err(e) => panic!("recovery should succeed once the loader works: {e}"),
        };
        assert_eq!(attempts.get(), 3);
        assert_eq!(got.bytes, good_bytes);
        assert_eq!(got.map, good_map);

        // Subsequent calls must not invoke the loader at all; the
        // returned reference is the same immutable snapshot every
        // time.
        let again = match cached_with(cell, || {
            panic!("loader must not run after a successful load is cached");
        }) {
            Ok(c) => c,
            Err(e) => panic!("cached snapshot should be served without error: {e}"),
        };
        assert_eq!(
            got as *const Cached, again as *const Cached,
            "repeated calls must hand back the same &'static Cached"
        );
        assert_eq!(attempts.get(), 3);
    }

    #[test]
    fn repeated_bytes_calls_return_same_cached_slice() {
        // Previously `revision()` re-read the file on every call while
        // `parsed()` was cached in a OnceLock — swapping the file on
        // disk after first load would make the handshake hash drift
        // from the live layout. The fix is that a single `load_fresh`
        // populates both bytes and parsed data, so `bytes(level)` is a
        // stable `&'static [u8]` for the lifetime of the process.
        for level in [Level::Range, Level::Embassy] {
            if !path(level).exists() {
                continue;
            }
            let a = bytes(level).unwrap();
            let b = bytes(level).unwrap();
            assert_eq!(a.as_ptr(), b.as_ptr(), "bytes() must be cached");
            assert_eq!(a.len(), b.len());
            // revision must also be a stable function of exactly those
            // bytes, so repeated calls return the same hash and the
            // hash is the one derivable from a.
            let mut hasher = Sha256::new();
            hasher.update(a);
            let hashed: [u8; 32] = hasher.finalize().into();
            assert_eq!(revision(level).unwrap(), hashed);
            assert_eq!(revision(level).unwrap(), revision(level).unwrap());
        }
    }
}
