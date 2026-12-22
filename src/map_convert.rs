//! Offline map conversion pipeline for Issue #56 (`fc-map-convert`).
//!
//! Converts user-supplied source maps into the versioned First Contact JSON
//! format validated by the #34 loader (`crate::sim::maps`). GR1 binary format
//! parsing is cleanly isolated behind `SourceKind::Gr1Pending` until
//! user-supplied sample files are provided.

use crate::sim::Level;
use crate::sim::maps::{MapFile, SCHEMA, SceneryData, SolidData, SpawnData};
use bevy::math::{EulerRot, Quat, Vec3};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const SYNTHETIC_FORMAT: &str = "fc-source-v1";

#[derive(Clone, Debug, PartialEq)]
pub struct ConvertOptions {
    pub input: PathBuf,
    pub output: Option<PathBuf>,
    pub level_override: Option<Level>,
    pub scale: f32,
    pub yaw_offset_deg: f32,
    pub force: bool,
    pub dry_run: bool,
    pub inspect: bool,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            input: PathBuf::new(),
            output: None,
            level_override: None,
            scale: 1.0,
            yaw_offset_deg: 0.0,
            force: false,
            dry_run: false,
            inspect: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    SyntheticJson,
    Gr1Pending,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectionReport {
    pub kind: SourceKind,
    pub source_path: PathBuf,
    pub companions_found: Vec<String>,
    pub missing_assets: Vec<String>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversionReport {
    pub level: Level,
    pub revision_short: String,
    pub solids: usize,
    pub scenery: usize,
    pub spawns: usize,
    pub warnings: Vec<String>,
    pub unsupported: Vec<String>,
    pub missing_assets: Vec<String>,
    pub wrote_output: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SyntheticSource {
    pub format: String,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub units_per_meter: Option<f32>,
    #[serde(default)]
    pub companion_assets: Vec<String>,
    pub spawns: Vec<SourceSpawn>,
    pub brushes: Vec<SourceBrush>,
    #[serde(default)]
    pub props: Vec<SourceProp>,
    #[serde(default)]
    pub unsupported_features: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SourceSpawn {
    pub pos: [f32; 2],
    pub yaw_deg: f32,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SourceBrush {
    pub material: String,
    pub pos: [f32; 3],
    #[serde(default)]
    pub rot_deg: Option<[f32; 3]>,
    pub size: [f32; 3],
    #[serde(default)]
    pub color: Option<u32>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SourceProp {
    pub kind: String,
    pub pos: [f32; 3],
    #[serde(default)]
    pub rot_deg: Option<[f32; 3]>,
    #[serde(default)]
    pub scale: Option<[f32; 3]>,
}

pub fn parse_level(s: &str) -> Result<Level, String> {
    match s.to_ascii_lowercase().as_str() {
        "range" => Ok(Level::Range),
        "embassy" => Ok(Level::Embassy),
        other => Err(format!(
            "unsupported map id '{other}' (expected 'range' or 'embassy')"
        )),
    }
}

pub fn detect_source_kind(path: &Path) -> Result<SourceKind, String> {
    if !path.exists() {
        return Err(format!("input path '{}' does not exist", path.display()));
    }
    if path.is_dir() {
        return Ok(SourceKind::Gr1Pending);
    }
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("json") => Ok(SourceKind::SyntheticJson),
        Some("map" | "env" | "sht" | "qob" | "rsb") => Ok(SourceKind::Gr1Pending),
        Some(ext) => Err(format!(
            "unsupported input extension '.{ext}' (expected synthetic '.json' or GR1 map file)"
        )),
        None => Err(format!(
            "cannot determine input format for '{}' (missing file extension)",
            path.display()
        )),
    }
}

pub fn inspect_source(path: &Path) -> Result<InspectionReport, String> {
    let kind = detect_source_kind(path)?;
    match kind {
        SourceKind::Gr1Pending => {
            let mut companions_found = Vec::new();
            let mut notes = vec![
                "GR1 binary parsing is pending user-supplied sample files (Issue #56).".to_owned(),
            ];
            if path.is_dir() {
                if let Ok(entries) = fs::read_dir(path) {
                    for entry in entries.flatten() {
                        if let Some(name) = entry.file_name().to_str() {
                            companions_found.push(name.to_owned());
                        }
                    }
                    companions_found.sort();
                }
            } else if let Some(parent) = path.parent()
                && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
            {
                for ext in ["map", "env", "sht", "cel", "mis"] {
                    let candidate = parent.join(format!("{stem}.{ext}"));
                    if candidate.exists() {
                        companions_found.push(format!("{stem}.{ext}"));
                    }
                }
            }
            if companions_found.is_empty() {
                notes.push("No companion files found alongside input.".to_owned());
            }
            Ok(InspectionReport {
                kind,
                source_path: path.to_path_buf(),
                companions_found,
                missing_assets: Vec::new(),
                notes,
            })
        }
        SourceKind::SyntheticJson => {
            let raw = fs::read_to_string(path)
                .map_err(|e| format!("failed to read '{}': {e}", path.display()))?;
            let src: SyntheticSource = serde_json::from_str(&raw)
                .map_err(|e| format!("failed to parse synthetic source '{}': {e}", path.display()))?;
            if src.format != SYNTHETIC_FORMAT {
                return Err(format!(
                    "unsupported synthetic source format '{}' (expected '{SYNTHETIC_FORMAT}')",
                    src.format
                ));
            }
            let base = path.parent().unwrap_or_else(|| Path::new("."));
            let mut companions_found = Vec::new();
            let mut missing_assets = Vec::new();
            for rel in &src.companion_assets {
                if base.join(rel).exists() {
                    companions_found.push(rel.clone());
                } else {
                    missing_assets.push(rel.clone());
                }
            }
            let mut notes = vec![format!(
                "Synthetic source: {} spawns, {} brushes, {} props",
                src.spawns.len(),
                src.brushes.len(),
                src.props.len()
            )];
            if !src.unsupported_features.is_empty() {
                notes.push(format!(
                    "Declared unsupported features: {}",
                    src.unsupported_features.join(", ")
                ));
            }
            Ok(InspectionReport {
                kind,
                source_path: path.to_path_buf(),
                companions_found,
                missing_assets,
                notes,
            })
        }
    }
}

fn map_solid_material(material: &str) -> Option<(&'static str, u32)> {
    Some(match material.to_ascii_lowercase().as_str() {
        "ground" | "soil" | "dirt" | "grass_ground" => ("ground", 0x5c6b4d),
        "backstop" | "berm" => ("backstop", 0x6f6250),
        "board" | "target" => ("board", 0xd7cbb8),
        "post" => ("post", 0x6c5844),
        "wall" | "concrete" | "plaster" => ("wall", 0x958c76),
        "brick" | "masonry" => ("brick", 0x8f5646),
        "lintel" => ("lintel", 0x888175),
        "crawlspace" => ("crawlspace", 0x766c5d),
        "bank" | "slope" => ("bank", 0x606b4f),
        "platform" | "deck" => ("platform", 0x7b756b),
        "wood" | "plank" => ("wood", 0x7c5a3d),
        "trunk" => ("trunk", 0x574231),
        "siding" => ("siding", 0x7a6550),
        "roof" | "tile" => ("roof", 0x6d473b),
        "timber" => ("timber", 0x6e5138),
        "beam" => ("beam", 0x624934),
        "gable" => ("gable", 0x7d6d5b),
        "ridge" => ("ridge", 0x5d3d33),
        "threshold" => ("threshold", 0x857f74),
        "step" | "stairs" => ("step", 0x8f897d),
        "moving plate" => ("moving plate", 0x999ea3),
        "rail" => ("rail", 0x4b4f54),
        "rail support" => ("rail support", 0x45494e),
        "metal" | "steel" => ("metal", 0x5e656b),
        "asphalt" | "road" => ("asphalt", 0x45484c),
        "stone" | "limestone" => ("stone", 0xa99a7b),
        "glass" | "window" => ("glass", 0x88a8b5),
        _ => return None,
    })
}

fn map_scenery_prop(kind: &str) -> Option<&'static str> {
    Some(match kind.to_ascii_lowercase().as_str() {
        "fir" | "pine" | "tree" => "fir",
        "shrub" | "bush" => "shrub",
        "grass" | "fern" => "grass",
        "rock" | "boulder" => "rock",
        _ => return None,
    })
}

fn serialize_map_bytes(file: &MapFile) -> Result<Vec<u8>, String> {
    let mut out = serde_json::to_vec_pretty(file)
        .map_err(|e| format!("failed to serialize output map: {e}"))?;
    out.push(b'\n');
    Ok(out)
}

pub fn sha256_short(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest: [u8; 32] = hasher.finalize().into();
    digest.iter().take(6).map(|b| format!("{b:02x}")).collect()
}

fn ensure_safe_output_path(input: &Path, output: &Path, force: bool) -> Result<(), String> {
    if output.is_dir() {
        return Err(format!(
            "output path '{}' is a directory; pass a destination file path",
            output.display()
        ));
    }
    if let (Ok(in_canon), Ok(out_canon)) = (fs::canonicalize(input), fs::canonicalize(output))
        && in_canon == out_canon
    {
        return Err(format!(
            "refusing to overwrite source file '{}' in place",
            input.display()
        ));
    }
    if output.exists() && !force {
        return Err(format!(
            "output file '{}' already exists (pass --force to overwrite)",
            output.display()
        ));
    }
    Ok(())
}

fn write_atomic(output: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let file_name = output
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("converted.map.json");
    let tmp = output.with_file_name(format!(".{file_name}.{}.tmp", std::process::id()));
    fs::write(&tmp, bytes)?;
    if let Err(err) = fs::rename(&tmp, output) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

pub fn convert(opts: &ConvertOptions) -> Result<ConversionReport, String> {
    if !opts.scale.is_finite() || opts.scale <= 0.0 {
        return Err(format!(
            "invalid --scale {} (must be finite and > 0)",
            opts.scale
        ));
    }
    if !opts.yaw_offset_deg.is_finite() {
        return Err(format!(
            "invalid --yaw-offset-deg {} (must be finite)",
            opts.yaw_offset_deg
        ));
    }
    if !opts.dry_run {
        let Some(output) = opts.output.as_deref() else {
            return Err("missing required --output <destination.map.json>".to_owned());
        };
        ensure_safe_output_path(&opts.input, output, opts.force)?;
    }

    let kind = detect_source_kind(&opts.input)?;
    if kind == SourceKind::Gr1Pending {
        return Err(format!(
            "GR1 source '{}' recognized, but GR1 binary parsing is pending user-supplied sample files (Issue #56). Run with --inspect to view detected companion files.",
            opts.input.display()
        ));
    }

    let raw = fs::read_to_string(&opts.input)
        .map_err(|e| format!("failed to read '{}': {e}", opts.input.display()))?;
    let src: SyntheticSource = serde_json::from_str(&raw)
        .map_err(|e| format!("failed to parse synthetic source '{}': {e}", opts.input.display()))?;
    if src.format != SYNTHETIC_FORMAT {
        return Err(format!(
            "unsupported synthetic source format '{}' (expected '{SYNTHETIC_FORMAT}')",
            src.format
        ));
    }

    let units_per_meter = src.units_per_meter.unwrap_or(1.0);
    if !units_per_meter.is_finite() || units_per_meter <= 0.0 {
        return Err(format!(
            "invalid units_per_meter {} in source (must be finite and > 0)",
            units_per_meter
        ));
    }
    let scale = opts.scale / units_per_meter;
    let yaw_offset_rad = opts.yaw_offset_deg.to_radians();
    let yaw_rot = Quat::from_rotation_y(yaw_offset_rad);

    let level = match opts.level_override {
        Some(level) => level,
        None => match src.id.as_deref() {
            Some(id) => parse_level(id)?,
            None => {
                return Err(
                    "source has no map id; pass --id range or --id embassy".to_owned(),
                );
            }
        },
    };

    let base_dir = opts.input.parent().unwrap_or_else(|| Path::new("."));
    let mut missing_assets = Vec::new();
    for rel in &src.companion_assets {
        if !base_dir.join(rel).exists() {
            missing_assets.push(rel.clone());
        }
    }

    let mut warnings = Vec::new();
    let mut unsupported = src.unsupported_features.clone();
    if !missing_assets.is_empty() {
        warnings.push(format!(
            "missing {} companion asset(s): {}",
            missing_assets.len(),
            missing_assets.join(", ")
        ));
    }

    let mut spawns = Vec::with_capacity(src.spawns.len());
    for s in &src.spawns {
        let p = yaw_rot * Vec3::new(s.pos[0] * scale, 0., s.pos[1] * scale);
        spawns.push(SpawnData {
            pos: [p.x, p.z],
            yaw: s.yaw_deg.to_radians() + yaw_offset_rad,
        });
    }

    let mut solids = Vec::with_capacity(src.brushes.len());
    for (i, b) in src.brushes.iter().enumerate() {
        let Some((mapped_name, default_color)) = map_solid_material(&b.material) else {
            unsupported.push(format!("brush[{i}]: unknown material '{}'", b.material));
            continue;
        };
        let pos = yaw_rot * (Vec3::from_array(b.pos) * scale);
        let local_rot = b.rot_deg.map_or(Quat::IDENTITY, |[rx, ry, rz]| {
            Quat::from_euler(
                EulerRot::YXZ,
                ry.to_radians(),
                rx.to_radians(),
                rz.to_radians(),
            )
        });
        let rot = (yaw_rot * local_rot).normalize();
        let size = Vec3::from_array(b.size) * scale;
        solids.push(SolidData {
            name: mapped_name.to_owned(),
            pos: pos.to_array(),
            rot: rot.to_array(),
            size: size.to_array(),
            color: b.color.unwrap_or(default_color),
        });
    }

    let mut scenery = Vec::with_capacity(src.props.len());
    for (i, p) in src.props.iter().enumerate() {
        let Some(mapped_kind) = map_scenery_prop(&p.kind) else {
            unsupported.push(format!("prop[{i}]: unknown scenery kind '{}'", p.kind));
            continue;
        };
        let pos = yaw_rot * (Vec3::from_array(p.pos) * scale);
        let local_rot = p.rot_deg.map_or(Quat::IDENTITY, |[rx, ry, rz]| {
            Quat::from_euler(
                EulerRot::YXZ,
                ry.to_radians(),
                rx.to_radians(),
                rz.to_radians(),
            )
        });
        let rot = (yaw_rot * local_rot).normalize();
        let prop_scale = p.scale.map_or(Vec3::ONE, Vec3::from_array) * scale;
        scenery.push(SceneryData {
            name: mapped_kind.to_owned(),
            pos: pos.to_array(),
            rot: rot.to_array(),
            scale: prop_scale.to_array(),
        });
    }

    if !unsupported.is_empty() {
        warnings.push(format!(
            "skipped {} unsupported feature(s)",
            unsupported.len()
        ));
    }

    let map_file = MapFile {
        schema: SCHEMA,
        id: crate::sim::maps::id(level).to_owned(),
        spawns,
        solids,
        scenery,
    };

    // Validate with the real #34 loader and build the collision Range.
    let range = map_file
        .to_range(level)
        .map_err(|e| format!("output failed #34 map validation: {e}"))?;

    // Verify every spawn fits a standing player without overlapping solid cover.
    for (i, spawn) in map_file.spawns.iter().enumerate() {
        let feet = Vec3::new(spawn.pos[0], 0.015, spawn.pos[1]);
        if range.overlaps(feet, 1.75) {
            return Err(format!(
                "spawn {i} at ({:.2}, {:.2}) overlaps solid geometry",
                spawn.pos[0], spawn.pos[1]
            ));
        }
    }

    let bytes = serialize_map_bytes(&map_file)?;
    let revision_short = sha256_short(&bytes);

    let wrote_output = if opts.dry_run {
        false
    } else {
        let output = opts.output.as_deref().unwrap();
        write_atomic(output, &bytes)
            .map_err(|e| format!("failed to write '{}': {e}", output.display()))?;
        true
    };

    Ok(ConversionReport {
        level,
        revision_short,
        solids: map_file.solids.len(),
        scenery: map_file.scenery.len(),
        spawns: map_file.spawns.len(),
        warnings,
        unsupported,
        missing_assets,
        wrote_output,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "fc-map-convert-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn courtyard_fixture() -> SyntheticSource {
        SyntheticSource {
            format: SYNTHETIC_FORMAT.to_owned(),
            id: Some("range".to_owned()),
            units_per_meter: Some(1.0),
            companion_assets: vec![],
            spawns: vec![
                SourceSpawn { pos: [-6., 6.], yaw_deg: 0. },
                SourceSpawn { pos: [6., 6.], yaw_deg: 0. },
                SourceSpawn { pos: [-6., -6.], yaw_deg: 180. },
                SourceSpawn { pos: [6., -6.], yaw_deg: 180. },
            ],
            brushes: vec![
                SourceBrush {
                    material: "soil".to_owned(),
                    pos: [0., -0.25, 0.],
                    rot_deg: None,
                    size: [40., 0.5, 40.],
                    color: None,
                },
                SourceBrush {
                    material: "concrete".to_owned(),
                    pos: [0., 1.0, 0.],
                    rot_deg: Some([0., 30., 0.]),
                    size: [4., 2.0, 0.4],
                    color: Some(0x9a9384),
                },
            ],
            props: vec![SourceProp {
                kind: "pine".to_owned(),
                pos: [10., 0., -10.],
                rot_deg: Some([0., 45., 0.]),
                scale: Some([1.2, 1.2, 1.2]),
            }],
            unsupported_features: vec![],
        }
    }

    #[test]
    fn synthetic_conversion_is_repeatable_and_passes_loader_and_spawn_safety() {
        let dir = temp_dir("repeat");
        let src_path = dir.join("courtyard.fcsrc.json");
        let out_a = dir.join("a.map.json");
        let out_b = dir.join("b.map.json");
        let src_bytes = serde_json::to_vec_pretty(&courtyard_fixture()).unwrap();
        fs::write(&src_path, &src_bytes).unwrap();

        let opts_a = ConvertOptions {
            input: src_path.clone(),
            output: Some(out_a.clone()),
            ..default_opts()
        };
        let opts_b = ConvertOptions {
            input: src_path.clone(),
            output: Some(out_b.clone()),
            ..default_opts()
        };

        let rep_a = convert(&opts_a).expect("first conversion");
        let rep_b = convert(&opts_b).expect("second conversion");
        assert_eq!(rep_a.revision_short, rep_b.revision_short);
        assert_eq!(fs::read(&out_a).unwrap(), fs::read(&out_b).unwrap());
        // Source file must remain completely untouched.
        assert_eq!(fs::read(&src_path).unwrap(), src_bytes);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn scale_and_orientation_transform_spawns_and_geometry_consistently() {
        let dir = temp_dir("transform");
        let src_path = dir.join("compound.json");
        let out_path = dir.join("embassy.map.json");
        let mut fixture = courtyard_fixture();
        fixture.id = Some("embassy".to_owned());
        fixture.units_per_meter = Some(100.0); // centimetres
        for s in &mut fixture.spawns {
            s.pos = [s.pos[0] * 100., s.pos[1] * 100.];
        }
        for b in &mut fixture.brushes {
            b.pos = [b.pos[0] * 100., b.pos[1] * 100., b.pos[2] * 100.];
            b.size = [b.size[0] * 100., b.size[1] * 100., b.size[2] * 100.];
        }
        for p in &mut fixture.props {
            p.pos = [p.pos[0] * 100., p.pos[1] * 100., p.pos[2] * 100.];
            p.scale = Some([120., 120., 120.]);
        }
        fs::write(&src_path, serde_json::to_vec_pretty(&fixture).unwrap()).unwrap();

        let rep = convert(&ConvertOptions {
            input: src_path,
            output: Some(out_path.clone()),
            yaw_offset_deg: 90.0,
            ..default_opts()
        })
        .expect("cm-scale rotated conversion");
        assert_eq!(rep.level, Level::Embassy);
        assert_eq!(rep.solids, 2);
        assert_eq!(rep.scenery, 1);

        let parsed: MapFile = serde_json::from_slice(&fs::read(&out_path).unwrap()).unwrap();
        parsed.validate(Level::Embassy).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_overwrite_without_force_and_rejects_obstructed_spawn() {
        let dir = temp_dir("safety");
        let src_path = dir.join("blocked.json");
        let out_path = dir.join("existing.map.json");
        fs::write(&out_path, b"keep-me").unwrap();

        let mut fixture = courtyard_fixture();
        // Put spawn 0 directly inside the central concrete wall at (0, 0).
        fixture.spawns[0].pos = [0., 0.];
        fs::write(&src_path, serde_json::to_vec_pretty(&fixture).unwrap()).unwrap();

        // Overwrite protection trips first without --force.
        let err = convert(&ConvertOptions {
            input: src_path.clone(),
            output: Some(out_path.clone()),
            force: false,
            ..default_opts()
        })
        .unwrap_err();
        assert!(err.contains("already exists"), "{err}");
        assert_eq!(fs::read(&out_path).unwrap(), b"keep-me");

        // With --force, spawn-safety catches the obstructed spawn and STILL preserves existing file.
        let err = convert(&ConvertOptions {
            input: src_path,
            output: Some(out_path.clone()),
            force: true,
            ..default_opts()
        })
        .unwrap_err();
        assert!(err.contains("overlaps solid geometry"), "{err}");
        assert_eq!(fs::read(&out_path).unwrap(), b"keep-me");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reports_missing_companions_unsupported_features_and_gr1_pending() {
        let dir = temp_dir("diag");
        let src_path = dir.join("partial.json");
        let mut fixture = courtyard_fixture();
        fixture.companion_assets = vec!["textures/missing.rsb".to_owned()];
        fixture.unsupported_features = vec!["dynamic_weather".to_owned()];
        fixture.brushes.push(SourceBrush {
            material: "unmapped_lava".to_owned(),
            pos: [3., 1., 3.],
            rot_deg: None,
            size: [1., 1., 1.],
            color: None,
        });
        fs::write(&src_path, serde_json::to_vec_pretty(&fixture).unwrap()).unwrap();

        let rep = convert(&ConvertOptions {
            input: src_path,
            output: None,
            dry_run: true,
            ..default_opts()
        })
        .expect("dry-run succeeds with diagnostics");
        assert!(!rep.wrote_output);
        assert_eq!(rep.missing_assets, vec!["textures/missing.rsb"]);
        assert_eq!(rep.unsupported.len(), 2);

        let gr1_path = dir.join("sample.map");
        fs::write(&gr1_path, b"stub").unwrap();
        let gr1_err = convert(&ConvertOptions {
            input: gr1_path.clone(),
            output: Some(dir.join("out.map.json")),
            ..default_opts()
        })
        .unwrap_err();
        assert!(gr1_err.contains("pending user-supplied sample files"), "{gr1_err}");

        let info = inspect_source(&gr1_path).expect("inspect gr1 path");
        assert_eq!(info.kind, SourceKind::Gr1Pending);

        let _ = fs::remove_dir_all(&dir);
    }

    fn default_opts() -> ConvertOptions {
        ConvertOptions::default()
    }
}
