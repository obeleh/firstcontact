//! Offline map conversion pipeline for Issue #56 (`fc-map-convert`).
//!
//! Converts user-supplied source maps into the versioned First Contact JSON
//! format validated by the #34 loader (`crate::sim::maps`). GR1 binary format
//! parsing is cleanly isolated behind `SourceKind::Gr1Pending` until
//! user-supplied sample files are provided.

use crate::glb;
use crate::gr1_map;
use crate::rsb;
use crate::sim::Level;
use crate::sim::chart;
use crate::sim::maps::{
    CollisionMesh, MAX_SCENERY, MAX_SIZE, MAX_SOLIDS, MIN_SCALE, MIN_SIZE, MapEnvironment, MapFile,
    SCHEMA, SPAWN_SLOTS, SceneryData, SolidData, SpawnData,
};
use bevy::math::{EulerRot, Quat, Vec3};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::hash_map::Entry;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const SYNTHETIC_FORMAT: &str = "fc-source-v1";

#[derive(Clone, Debug, PartialEq)]
pub struct ConvertOptions {
    pub input: PathBuf,
    pub output: Option<PathBuf>,
    pub mission: Option<PathBuf>,
    pub textures_out: Option<PathBuf>,
    pub visual_glb_out: Option<PathBuf>,
    pub visual_scene: Option<String>,
    pub level_override: Option<Level>,
    pub scale: f32,
    pub yaw_offset_deg: f32,
    pub force: bool,
    pub dry_run: bool,
    pub inspect: bool,
    /// Pre-encode converted textures into GPU-compressed KTX2 BC3 with mipmaps (#128).
    pub ktx2: bool,
    /// Optional per-surface physical material overrides (`(pattern, category)`),
    /// checked case-insensitively before heuristic classification (#94).
    pub material_overrides: Vec<(String, String)>,
    /// Bake a minimap chart into the output (#137). On by default.
    pub minimap: bool,
    /// Add a minimap to an already converted `.map.json` instead of converting.
    pub add_minimap: bool,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            input: PathBuf::new(),
            output: None,
            mission: None,
            textures_out: None,
            visual_glb_out: None,
            visual_scene: None,
            level_override: None,
            scale: 1.0,
            yaw_offset_deg: 0.0,
            force: false,
            dry_run: false,
            inspect: false,
            ktx2: false,
            material_overrides: Vec::new(),
            minimap: true,
            add_minimap: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    SyntheticJson,
    Gr1Map,
    Gr1Env,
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
    pub textures_converted: usize,
    pub warnings: Vec<String>,
    pub unsupported: Vec<String>,
    pub missing_assets: Vec<String>,
    pub unknown_materials: Vec<String>,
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
        "castle" => Ok(Level::Castle),
        other => Err(format!(
            "unsupported map id '{other}' (expected 'range', 'embassy', or 'castle')"
        )),
    }
}

pub fn detect_source_kind(path: &Path) -> Result<SourceKind, String> {
    if !path.exists() {
        return Err(format!("input path '{}' does not exist", path.display()));
    }
    if path.is_dir() {
        return Err(format!(
            "input path '{}' is a directory; pass a .map, .env, or synthetic .json file",
            path.display()
        ));
    }
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("json") => Ok(SourceKind::SyntheticJson),
        Some("map") => Ok(SourceKind::Gr1Map),
        Some("env") => Ok(SourceKind::Gr1Env),
        Some(ext) => Err(format!(
            "unsupported input extension '.{ext}' (expected '.map', '.env', or synthetic '.json')"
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
        SourceKind::Gr1Map | SourceKind::Gr1Env => {
            let (map_path, env_opt) = resolve_gr1_paths(path, kind)?;
            let raw = fs::read(&map_path)
                .map_err(|e| format!("failed to read GR1 map '{}': {e}", map_path.display()))?;
            let gr1 = gr1_map::parse_gr1_map(&raw)?;
            let parent = map_path.parent().unwrap_or_else(|| Path::new("."));
            let mut companions_found = Vec::new();
            let mut missing_assets = Vec::new();
            if let Some(stem) = map_path.file_stem().and_then(|s| s.to_str()) {
                for ext in ["map", "env", "sht", "mis"] {
                    let candidate = parent.join(format!("{stem}.{ext}"));
                    if candidate.exists() {
                        companions_found.push(format!("{stem}.{ext}"));
                    }
                }
            }
            for tex in &gr1.textures {
                if !tex.filename.is_empty() && !parent.join(&tex.filename).exists() {
                    missing_assets.push(tex.filename.clone());
                }
            }
            let mut notes = vec![format!(
                "GR1 {} ({} materials, {} textures, {} geometry objects)",
                gr1.signature,
                gr1.materials.len(),
                gr1.textures.len(),
                gr1.geometries.len()
            )];
            if let Some(env) = env_opt {
                if let Some(sky) = env.skybox_file {
                    notes.push(format!("Skybox: {sky}"));
                }
                if let Some(cm) = env.command_map_bitmap {
                    notes.push(format!("Command map bitmap: {cm}"));
                }
            }
            Ok(InspectionReport {
                kind,
                source_path: map_path,
                companions_found,
                missing_assets,
                notes,
            })
        }
        SourceKind::SyntheticJson => {
            let raw = fs::read_to_string(path)
                .map_err(|e| format!("failed to read '{}': {e}", path.display()))?;
            let src: SyntheticSource = serde_json::from_str(&raw).map_err(|e| {
                format!("failed to parse synthetic source '{}': {e}", path.display())
            })?;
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

/// Bake the minimap chart into `file` unless `--no-minimap` was given (#137).
/// `extra` holds solids that guide the chart without being in the file.
fn bake_minimap(
    file: &mut MapFile,
    extra: &[SolidData],
    level: Level,
    opts: &ConvertOptions,
) -> Result<(), String> {
    if !opts.minimap {
        return Ok(());
    }
    file.minimap = chart::bake(file, extra);
    file.validate(level)
        .map_err(|e| format!("baked minimap failed validation: {e}"))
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

fn resolve_gr1_paths(
    path: &Path,
    kind: SourceKind,
) -> Result<(PathBuf, Option<gr1_map::Gr1Env>), String> {
    match kind {
        SourceKind::Gr1Map => Ok((path.to_path_buf(), None)),
        SourceKind::Gr1Env => {
            let text = fs::read_to_string(path)
                .map_err(|e| format!("failed to read GR1 .env '{}': {e}", path.display()))?;
            let env = gr1_map::parse_gr1_env(&text);
            let map_path = gr1_map::resolve_env_map_path(path, &env).ok_or_else(|| {
                format!(
                    "GR1 .env '{}' does not specify <MapFileName>",
                    path.display()
                )
            })?;
            if !map_path.exists() {
                return Err(format!(
                    "GR1 .env '{}' references missing map file '{}'",
                    path.display(),
                    map_path.display()
                ));
            }
            Ok((map_path, Some(env)))
        }
        SourceKind::SyntheticJson => Err("internal error: expected GR1 source".to_owned()),
    }
}

fn rgb_to_u32(rgb: [f32; 3]) -> u32 {
    let r = (rgb[0].clamp(0., 1.) * 255.).round() as u32;
    let g = (rgb[1].clamp(0., 1.) * 255.).round() as u32;
    let b = (rgb[2].clamp(0., 1.) * 255.).round() as u32;
    (r << 16) | (g << 8) | b
}

pub use crate::sim::surface_class::{
    MaterialClassification, classify_physical_material, is_combined_tree_material,
    is_passthrough_material,
};

fn classify_gr1_solid(name: &str, mat_name: Option<&str>) -> (&'static str, u32) {
    let lower = format!(
        "{} {}",
        name.to_ascii_lowercase(),
        mat_name.unwrap_or("").to_ascii_lowercase()
    );
    if lower.contains("ground") || lower.contains("terrain") || lower.contains("grass") {
        ("ground", 0x5c6b4d)
    } else if lower.contains("wood") || lower.contains("plank") || lower.contains("timber") {
        ("wood", 0x7c5a3d)
    } else if lower.contains("brick") || lower.contains("masonry") {
        ("brick", 0x8f5646)
    } else if lower.contains("metal") || lower.contains("steel") || lower.contains("iron") {
        ("metal", 0x5e656b)
    } else if lower.contains("asphalt") || lower.contains("road") {
        ("asphalt", 0x45484c)
    } else if lower.contains("glass") || lower.contains("window") {
        ("glass", 0x88a8b5)
    } else if lower.contains("roof") || lower.contains("tile") {
        ("roof", 0x6d473b)
    } else if lower.contains("stone") || lower.contains("castle") {
        ("stone", 0xa99a7b)
    } else {
        ("wall", 0x958c76)
    }
}

fn classify_gr1_scenery(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if lower.contains("shrub") || lower.contains("bush") {
        "shrub"
    } else if lower.contains("rock") || lower.contains("boulder") {
        "rock"
    } else if lower.contains("grass") || lower.contains("fern") {
        "grass"
    } else {
        "fir"
    }
}

fn index_dir_ci(dir: &Path) -> std::collections::HashMap<String, PathBuf> {
    let mut map = std::collections::HashMap::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                map.insert(name.to_ascii_lowercase(), entry.path());
            }
        }
    }
    map
}

fn encode_texture(img: &rsb::RsbImage, ktx2: bool, alpha_mask: bool) -> Result<Vec<u8>, String> {
    if ktx2 {
        crate::ktx2_enc::encode_rgba8_to_ktx2_bc3(&img.rgba, img.width, img.height, alpha_mask)
    } else {
        Ok(img.to_png_bytes())
    }
}

fn convert_gr1(opts: &ConvertOptions, kind: SourceKind) -> Result<ConversionReport, String> {
    let (map_path, env_opt) = resolve_gr1_paths(&opts.input, kind)?;
    let raw = fs::read(&map_path)
        .map_err(|e| format!("failed to read GR1 map '{}': {e}", map_path.display()))?;
    let gr1 = gr1_map::parse_gr1_map(&raw)?;
    if gr1.geometries.is_empty() {
        return Err(format!(
            "GR1 map '{}' contains no geometry objects",
            map_path.display()
        ));
    }

    let level = opts.level_override.unwrap_or(Level::Range);
    let scale = opts.scale;
    let yaw_rad = opts.yaw_offset_deg.to_radians();
    let yaw_rot = Quat::from_rotation_y(yaw_rad);

    // GR1 is Z-up (x, y, z) -> First Contact Y-up (x, z, -y).
    // Normalize vertical floor so the primary room floor sits at y = 0.
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut floor_z = f32::INFINITY;
    for g in &gr1.geometries {
        min_x = min_x.min(g.min[0]);
        max_x = max_x.max(g.max[0]);
        min_y = min_y.min(g.min[1]);
        max_y = max_y.max(g.max[1]);
        if g.kind_mn == 4 {
            floor_z = floor_z.min(g.min[2]);
        }
    }
    if !floor_z.is_finite() {
        floor_z = 0.;
    }
    let center_x = 0.5 * (min_x + max_x);
    let center_y = 0.5 * (min_y + max_y);

    let to_fc = |gx: f32, gy: f32, gz: f32| -> Vec3 {
        let local = Vec3::new(
            (gx - center_x) * scale,
            (gz - floor_z) * scale,
            -(gy - center_y) * scale,
        );
        yaw_rot * local
    };

    let parent = map_path.parent().unwrap_or_else(|| Path::new("."));
    let dir_files = index_dir_ci(parent);
    let mut missing_assets = Vec::new();
    let mut warnings = Vec::new();
    let mut unsupported = Vec::new();
    let map_name = map_path.file_name().unwrap_or_default().to_string_lossy();
    let mut texture_colors: Vec<Option<u32>> = vec![None; gr1.textures.len()];
    let mut encoded_textures: Vec<Option<(Vec<u8>, bool)>> = vec![None; gr1.textures.len()];
    let mut texture_imgs: Vec<Option<rsb::RsbImage>> = vec![None; gr1.textures.len()];
    let mut textures_converted = 0usize;
    let mut written_textures: std::collections::HashSet<String> = std::collections::HashSet::new();

    for (idx, tex) in gr1.textures.iter().enumerate() {
        if tex.filename.is_empty() {
            continue;
        }
        let lookup_name = Path::new(&tex.filename.replace('\\', "/"))
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&tex.filename)
            .to_ascii_lowercase();
        let Some(found_path) = dir_files.get(&lookup_name) else {
            missing_assets.push(tex.filename.clone());
            continue;
        };
        let Ok(rsb_bytes) = fs::read(found_path) else {
            missing_assets.push(tex.filename.clone());
            continue;
        };
        match rsb::parse_rsb(&rsb_bytes) {
            Ok(img) => {
                let [r, g, b] = img.average_rgb();
                texture_colors[idx] =
                    Some((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b));
                let has_alpha = img.rgba.chunks_exact(4).any(|px| px[3] < 240);
                let need_tex =
                    opts.visual_glb_out.is_some() || (opts.textures_out.is_some() && !opts.dry_run);
                if need_tex {
                    let encoded = encode_texture(&img, opts.ktx2, has_alpha)?;
                    if let Some(tex_dir) = opts.textures_out.as_deref()
                        && !opts.dry_run
                        && written_textures.insert(lookup_name.clone())
                    {
                        let stem = Path::new(&lookup_name)
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("texture");
                        let ext = if opts.ktx2 { "ktx2" } else { "png" };
                        let dest = tex_dir.join(format!("{stem}.{ext}"));
                        if dest.exists() && !opts.force {
                            return Err(format!(
                                "texture output '{}' already exists (pass --force to overwrite)",
                                dest.display()
                            ));
                        }
                        write_atomic(&dest, &encoded).map_err(|e| {
                            format!(
                                "failed to write converted texture '{}': {e}",
                                dest.display()
                            )
                        })?;
                        textures_converted += 1;
                    }
                    if opts.visual_glb_out.is_some() {
                        encoded_textures[idx] = Some((encoded, has_alpha));
                        texture_imgs[idx] = Some(img);
                    }
                }
            }
            Err(err) => {
                unsupported.push(format!("{map_name} texture '{}': {err}", tex.filename));
            }
        }
    }
    if !missing_assets.is_empty() {
        warnings.push(format!(
            "{map_name} is missing {} companion .rsb texture(s): {}",
            missing_assets.len(),
            missing_assets.join(", ")
        ));
    }

    let ground_w = ((max_x - min_x) * scale + 16.).clamp(20., MAX_SIZE);
    let ground_d = ((max_y - min_y) * scale + 16.).clamp(20., MAX_SIZE);
    let mut solids = vec![SolidData {
        name: "ground".to_owned(),
        pos: [0., -0.25, 0.],
        rot: Quat::IDENTITY.to_array(),
        size: [ground_w, 0.5, ground_d],
        color: 0x5c6b4d,
        collision_only: false,
        material: None,
    }];
    let mut scenery = Vec::new();

    let terrain_area = (max_x - min_x) * (max_y - min_y);
    for g in &gr1.geometries {
        let dx = (g.max[0] - g.min[0]).abs() * scale;
        let dy = (g.max[1] - g.min[1]).abs() * scale;
        let dz = (g.max[2] - g.min[2]).abs() * scale;
        let cx = 0.5 * (g.min[0] + g.max[0]);
        let cy = 0.5 * (g.min[1] + g.max[1]);
        let cz = 0.5 * (g.min[2] + g.max[2]);
        let fc_pos = to_fc(cx, cy, cz);

        if g.kind_mn == 35 || g.name.starts_with("++") {
            if scenery.len() >= MAX_SCENERY {
                unsupported.push(format!("scenery '{}' skipped (MAX_SCENERY)", g.name));
                continue;
            }
            let s = (dz / 6.0).clamp(0.4, 3.0).clamp(MIN_SCALE, 100.0);
            scenery.push(SceneryData {
                name: classify_gr1_scenery(&g.name).to_owned(),
                // Scenery models are anchored at the base. Keep the source
                // elevation relative to the same floor as the room mesh.
                pos: to_fc(cx, cy, g.min[2]).to_array(),
                rot: yaw_rot.to_array(),
                scale: [s, s, s],
            });
            continue;
        }

        // Prefer decomposed wall & elevated-floor slabs so hollow rooms stay hollow.
        if !g.slabs.is_empty() {
            for slab in &g.slabs {
                if solids.len() >= MAX_SOLIDS {
                    unsupported.push(format!("geometry '{}' slab skipped (MAX_SOLIDS)", g.name));
                    break;
                }
                let sdx = (slab.max[0] - slab.min[0]).abs() * scale;
                let sdy = (slab.max[1] - slab.min[1]).abs() * scale;
                let sdz = (slab.max[2] - slab.min[2]).abs() * scale;
                // Skip ground-level horizontal faces already represented by the ground plane.
                if slab.is_floor && (0.5 * (slab.min[2] + slab.max[2]) - floor_z) * scale < 0.45 {
                    continue;
                }
                let scx = 0.5 * (slab.min[0] + slab.max[0]);
                let scy = 0.5 * (slab.min[1] + slab.max[1]);
                let scz = 0.5 * (slab.min[2] + slab.max[2]);
                let spos = to_fc(scx, scy, scz);
                let sx = sdx.clamp(0.30, MAX_SIZE);
                let sy = sdz.clamp(0.25, MAX_SIZE);
                let sz = sdy.clamp(0.30, MAX_SIZE);
                let tex_name = slab
                    .texture_index
                    .and_then(|i| gr1.textures.get(i))
                    .map(|t| t.filename.as_str());
                let mat = slab.material_index.and_then(|i| gr1.materials.get(i));
                let (solid_name, fallback_color) =
                    classify_gr1_solid(tex_name.unwrap_or(&g.name), mat.map(|m| m.name.as_str()));
                let tex_color = slab
                    .texture_index
                    .and_then(|i| texture_colors.get(i).copied().flatten());
                let color = tex_color
                    .or_else(|| {
                        mat.map(|m| rgb_to_u32(m.diffuse_rgb))
                            .filter(|&c| c != 0 && c != 0xffffff)
                    })
                    .unwrap_or(fallback_color);
                solids.push(SolidData {
                    name: solid_name.to_owned(),
                    pos: [spos.x, spos.y.max(sy * 0.5), spos.z],
                    rot: yaw_rot.to_array(),
                    size: [sx, sy, sz],
                    color,
                    collision_only: false,
                    material: None,
                });
            }
            continue;
        }

        // Fallback for vertex-only meshes without face arrays: skip outer terrain shell.
        if dx * dy > terrain_area * 0.5 * scale * scale {
            continue;
        }
        if solids.len() >= MAX_SOLIDS {
            unsupported.push(format!("geometry '{}' skipped (MAX_SOLIDS)", g.name));
            continue;
        }
        let sx = dx.clamp(MIN_SIZE.max(0.2), MAX_SIZE);
        let sy = dz.clamp(MIN_SIZE.max(0.2), MAX_SIZE);
        let sz = dy.clamp(MIN_SIZE.max(0.2), MAX_SIZE);
        let tex_name = g
            .primary_texture
            .and_then(|i| gr1.textures.get(i))
            .map(|t| t.filename.as_str());
        let mat = g.primary_material.and_then(|idx| gr1.materials.get(idx));
        let (solid_name, fallback_color) =
            classify_gr1_solid(tex_name.unwrap_or(&g.name), mat.map(|m| m.name.as_str()));
        let tex_color = g
            .primary_texture
            .and_then(|i| texture_colors.get(i).copied().flatten());
        let color = tex_color
            .or_else(|| {
                mat.map(|m| rgb_to_u32(m.diffuse_rgb))
                    .filter(|&c| c != 0 && c != 0xffffff)
            })
            .unwrap_or(fallback_color);
        let pos_y = (fc_pos.y).max(sy * 0.5);
        solids.push(SolidData {
            name: solid_name.to_owned(),
            pos: [fc_pos.x, pos_y, fc_pos.z],
            rot: yaw_rot.to_array(),
            size: [sx, sy, sz],
            color,
            collision_only: false,
            material: None,
        });
    }

    // Build a temporary Range to verify spawn clearance before choosing final spawns.
    let probe_file = MapFile {
        schema: SCHEMA,
        id: crate::sim::maps::id(level).to_owned(),
        spawns: vec![
            SpawnData {
                pos: [0., 0.],
                yaw: 0.
            };
            SPAWN_SLOTS
        ],
        solids: solids.clone(),
        scenery: scenery.clone(),
        ..MapFile::default()
    };
    let probe_range = probe_file
        .to_range(level)
        .map_err(|e| format!("converted GR1 geometry failed #34 validation: {e}"))?;

    // Collect candidate spawns from companion .mis file if available.
    let mission_path = opts.mission.clone().or_else(|| {
        let stem = map_path.file_stem()?.to_str()?;
        let sibling = parent.join(format!("{stem}.mis"));
        sibling.exists().then_some(sibling)
    });
    let mut spawns = Vec::new();
    if let Some(mis_path) = mission_path {
        let mis_text = fs::read_to_string(&mis_path)
            .map_err(|e| format!("failed to read GR1 .mis '{}': {e}", mis_path.display()))?;
        let mut zones = gr1_map::parse_gr1_mission_zones(&mis_text);
        // Prefer multiplayer "Map Base" zones first, then insertion/map points.
        zones.sort_by_key(|z| {
            let l = z.name.to_ascii_lowercase();
            if l.contains("map base") {
                0
            } else if l.contains("insertion") {
                1
            } else if l.contains("map point") {
                2
            } else {
                3
            }
        });
        for z in zones {
            if spawns.len() >= SPAWN_SLOTS {
                break;
            }
            let p = to_fc(z.center[0], z.center[1], z.center[2]);
            let feet = Vec3::new(p.x, 0.015, p.z);
            if !probe_range.overlaps(feet, 1.75) {
                spawns.push(SpawnData {
                    pos: [p.x, p.z],
                    yaw: z.yaw_rad + yaw_rad,
                });
            }
        }
    }

    // Fill any remaining spawn slots with clear perimeter positions on the ground plane.
    let half_w = (ground_w * 0.35).clamp(8.0, 45.0);
    let half_d = (ground_d * 0.35).clamp(8.0, 45.0);
    let fallback_candidates = [
        ([-half_w, half_d], 0.0f32),
        ([half_w, half_d], 0.0),
        ([-half_w, -half_d], std::f32::consts::PI),
        ([half_w, -half_d], std::f32::consts::PI),
        ([0., half_d], 0.0),
        ([0., -half_d], std::f32::consts::PI),
        ([-half_w, 0.], -std::f32::consts::FRAC_PI_2),
        ([half_w, 0.], std::f32::consts::FRAC_PI_2),
    ];
    for (pos, yaw) in fallback_candidates {
        if spawns.len() >= SPAWN_SLOTS {
            break;
        }
        let feet = Vec3::new(pos[0], 0.015, pos[1]);
        if !probe_range.overlaps(feet, 1.75) {
            spawns.push(SpawnData { pos, yaw });
        }
    }

    let environment = env_opt.as_ref().and_then(|env| {
        if env.fog_color.is_none() && env.fog_near.is_none() && env.fog_far.is_none() {
            return None;
        }
        Some(MapEnvironment {
            fog_color: env.fog_color,
            fog_start: env.fog_near.map(|v| v.max(55.)),
            fog_end: env.fog_far.map(|f| f.max(240.)),
            sun_direction: Some([12., 16., 8.]),
            sun_illuminance: Some(68000.),
            ambient_brightness: Some(9500.),
            ..Default::default()
        })
    });

    // The trimesh export below drops the slabs; keep them to guide the minimap.
    let chart_solids = solids.clone();

    // Optional full-fidelity .glb visual mesh + collision trimesh export.
    let mut visual_scene = None;
    let mut collision_mesh = None;
    let mut unknown_materials: Vec<String> = Vec::new();
    if let Some(glb_out) = opts.visual_glb_out.as_deref() {
        let mut glb_materials: Vec<glb::GlbMaterial> = Vec::new();
        let mut mat_map = std::collections::HashMap::new();
        let mut glb_primitives: Vec<glb::GlbPrimitive> = Vec::new();
        let mut col_verts: Vec<[f32; 3]> = Vec::new();
        let mut col_indices: Vec<[u32; 3]> = Vec::new();
        let mut col_tri_materials: Vec<u8> = Vec::new();
        let col_palette: Vec<String> = crate::sim::maps::PHYSICAL_SURFACES
            .iter()
            .map(|&s| s.to_owned())
            .collect();
        let mut unknown_mat_set: std::collections::BTreeSet<String> =
            std::collections::BTreeSet::new();

        let to_fc_norm = |nx: f32, ny: f32, nz: f32| -> [f32; 3] {
            (yaw_rot * Vec3::new(nx, nz, -ny))
                .normalize_or(Vec3::Y)
                .to_array()
        };

        for g in &gr1.geometries {
            for sm in &g.submeshes {
                // For 2-texture ground submeshes (macro ground/darkmap + repeating detail),
                // bake macro color into COLOR_0 and bind the crisp repeating detail texture
                // on UV channel 1 (brightened for MODULATE2X).
                let use_detail = sm.detail_texture_index.is_some()
                    && sm.detail_uvs.is_some()
                    && sm
                        .texture_index
                        .and_then(|ti| texture_imgs.get(ti).and_then(Option::as_ref))
                        .is_some()
                    && sm
                        .detail_texture_index
                        .and_then(|di| texture_imgs.get(di).and_then(Option::as_ref))
                        .is_some();

                let mat_key = if use_detail {
                    sm.detail_texture_index
                } else {
                    sm.texture_index
                };
                // A bitmap can be both a regular surface and a brightened
                // detail layer. Untextured surfaces keep their own tint.
                let fallback = if mat_key
                    .and_then(|i| texture_imgs.get(i))
                    .is_some_and(Option::is_some)
                {
                    None
                } else {
                    sm.material_index
                };
                let mat_idx = match mat_map.entry((mat_key, use_detail, fallback)) {
                    Entry::Occupied(entry) => *entry.get(),
                    Entry::Vacant(entry) => {
                        let id = glb_materials.len();
                        let (encoded, alpha_mask, name) = match mat_key {
                            Some(ti) => {
                                let name = gr1
                                    .textures
                                    .get(ti)
                                    .map(|t| t.filename.clone())
                                    .unwrap_or_else(|| format!("tex_{ti}"));
                                if use_detail
                                    && let Some(img) = texture_imgs.get(ti).and_then(Option::as_ref)
                                {
                                    let detail =
                                        encode_texture(&img.modulate2x(), opts.ktx2, false)?;
                                    (Some(detail), false, name)
                                } else {
                                    let (bytes, alpha) = encoded_textures
                                        .get_mut(ti)
                                        .and_then(Option::take)
                                        .map_or((None, false), |(p, a)| (Some(p), a));
                                    (bytes, alpha, name)
                                }
                            }
                            None => (None, false, "default_stone".to_owned()),
                        };
                        let base_color = if encoded.is_some() {
                            [1., 1., 1., 1.]
                        } else if let Some(mi) = sm.material_index
                            && let Some(m) = gr1.materials.get(mi)
                        {
                            [m.diffuse_rgb[0], m.diffuse_rgb[1], m.diffuse_rgb[2], 1.]
                        } else {
                            [0.65, 0.62, 0.56, 1.]
                        };
                        let (png_bytes, ktx2_bytes) = if opts.ktx2 {
                            (None, encoded)
                        } else {
                            (encoded, None)
                        };
                        glb_materials.push(glb::GlbMaterial {
                            name,
                            base_color,
                            roughness: 0.90,
                            png_bytes,
                            ktx2_bytes,
                            alpha_mask,
                            double_sided: true,
                        });
                        *entry.insert(id)
                    }
                };

                let mut positions = Vec::with_capacity(sm.positions.len());
                let mut normals = Vec::with_capacity(sm.normals.len());
                for (p, n) in sm.positions.iter().zip(sm.normals.iter()) {
                    positions.push(to_fc(p[0], p[1], p[2]).to_array());
                    normals.push(to_fc_norm(n[0], n[1], n[2]));
                }
                let mut indices = Vec::with_capacity(sm.indices.len() * 3);
                // Flip winding for Z-up -> Y-up right-handed conversion: [a, c, b],
                // and align vertex normals with outward geometric face normals so
                // shadows and sunlight never invert on individual triangles.
                for &[a, b, c] in &sm.indices {
                    let (ia, ib, ic) = (a as usize, c as usize, b as usize);
                    let pa = Vec3::from_array(positions[ia]);
                    let pb = Vec3::from_array(positions[ib]);
                    let pc = Vec3::from_array(positions[ic]);
                    let face_n = (pb - pa).cross(pc - pa).normalize_or(Vec3::Y);
                    for i in [ia, ib, ic] {
                        let vn = Vec3::from_array(normals[i]);
                        if vn.dot(face_n) < 0.1 {
                            normals[i] = face_n.to_array();
                        }
                    }
                    indices.extend_from_slice(&[a, c, b]);
                }
                let mat_name = &glb_materials[mat_idx].name;
                let mat_alpha = glb_materials[mat_idx].alpha_mask;
                let passthrough = is_passthrough_material(mat_name, mat_alpha);
                let tree_trunk_only = passthrough && is_combined_tree_material(mat_name);
                let phys_class = if tree_trunk_only {
                    MaterialClassification {
                        category: "wood",
                        matched: true,
                    }
                } else {
                    classify_physical_material(&g.name, Some(mat_name), &opts.material_overrides)
                };
                let phys_idx = crate::sim::maps::PHYSICAL_SURFACES
                    .iter()
                    .position(|&m| m == phys_class.category)
                    .unwrap_or(0) as u8;
                if (!passthrough || tree_trunk_only)
                    && col_verts.len() + positions.len() <= 98_000
                    && col_indices.len() + sm.indices.len() <= 148_000
                {
                    // Overrides and known materials win over atlas regions.
                    let atlas = if phys_class.matched || use_detail {
                        None
                    } else {
                        crate::sim::surface_class::atlas_region(mat_name)
                    };
                    if !phys_class.matched {
                        unknown_mat_set.insert(mat_name.clone());
                    }
                    let min_y = positions.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
                    let max_y = positions
                        .iter()
                        .map(|p| p[1])
                        .fold(f32::NEG_INFINITY, f32::max);
                    let trunk_top = min_y + (max_y - min_y) * 0.42;
                    let base = col_verts.len() as u32;
                    let mut pushed_any = false;
                    for &[a, b, c] in &sm.indices {
                        if tree_trunk_only {
                            let pa = Vec3::from_array(positions[a as usize]);
                            let pb = Vec3::from_array(positions[c as usize]);
                            let pc = Vec3::from_array(positions[b as usize]);
                            let centroid_y = (pa.y + pb.y + pc.y) / 3.0;
                            let face_n = (pb - pa).cross(pc - pa).normalize_or(Vec3::Y);
                            if centroid_y > trunk_top || face_n.y.abs() >= 0.45 {
                                continue;
                            }
                        }
                        if !pushed_any {
                            col_verts.extend_from_slice(&positions);
                            pushed_any = true;
                        }
                        col_indices.push([base + a, base + c, base + b]);
                        let region = atlas
                            .as_ref()
                            .and_then(|r| r.classify(&sm.uvs, [a, b, c].map(|i| i as usize)));
                        col_tri_materials.push(region.unwrap_or(phys_idx));
                    }
                }
                let (prim_uvs, prim_colors) = if use_detail {
                    let macro_img = texture_imgs[sm.texture_index.unwrap()].as_ref().unwrap();
                    let cols: Vec<[f32; 4]> = sm
                        .uvs
                        .iter()
                        .map(|&[u, v]| {
                            let [r, g, b] = macro_img.sample_rgb_linear(u, v);
                            // Gentle lift so shadowed grass stays natural olive-green instead of black.
                            [
                                (r * 1.15 + 0.03).clamp(0., 1.),
                                (g * 1.18 + 0.04).clamp(0., 1.),
                                (b * 1.12 + 0.02).clamp(0., 1.),
                                1.0,
                            ]
                        })
                        .collect();
                    (sm.detail_uvs.clone().unwrap(), Some(cols))
                } else {
                    (sm.uvs.clone(), None)
                };
                glb_primitives.push(glb::GlbPrimitive {
                    positions,
                    normals,
                    uvs: prim_uvs,
                    colors: prim_colors,
                    indices,
                    material: mat_idx,
                });
            }
        }

        if !glb_primitives.is_empty() {
            if !opts.dry_run {
                if glb_out.exists() && !opts.force {
                    return Err(format!(
                        "visual .glb output '{}' already exists (pass --force to overwrite)",
                        glb_out.display()
                    ));
                }
                let glb_bytes = glb::encode_glb(&glb_materials, &glb_primitives)?;
                write_atomic(glb_out, &glb_bytes)
                    .map_err(|e| format!("failed to write '{}': {e}", glb_out.display()))?;
            }
            let rel = opts.visual_scene.clone().unwrap_or_else(|| {
                let fname = glb_out
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("map.glb");
                format!("maps/{fname}")
            });
            visual_scene = Some(rel);
            if !col_indices.is_empty() {
                // Exact trimesh replaces coarse slab proxies for both collision and raycasts,
                // while preserving explicit trunk colliders and the safety floor.
                solids.retain(|s| s.name == "trunk" || (s.name == "ground" && s.pos[1] < 0.));
                for s in &mut solids {
                    s.collision_only = true;
                }
                collision_mesh = Some(CollisionMesh {
                    vertices: col_verts,
                    indices: col_indices,
                    materials: col_palette,
                    tri_materials: col_tri_materials,
                });
                unknown_materials = unknown_mat_set.into_iter().collect();
            } else {
                for s in &mut solids {
                    s.collision_only = true;
                }
            }
        }
    }

    let mut map_file = MapFile {
        schema: SCHEMA,
        id: crate::sim::maps::id(level).to_owned(),
        spawns,
        solids,
        scenery,
        visual_scene,
        environment,
        collision_mesh,
        ..MapFile::default()
    };
    let range = map_file
        .to_range(level)
        .map_err(|e| format!("output failed #34 map validation: {e}"))?;
    // When exact trimesh collision is present, relocate any fallback spawn that
    // overlaps the trimesh onto a clear, grounded, well-separated walkable point.
    if map_file.collision_mesh.is_some() {
        let is_clear = |x: f32, z: f32| -> bool {
            let Some(y) = range.spawn_height(x, z) else {
                return false;
            };
            !range.overlaps(Vec3::new(x, y + 0.015, z), 1.75)
                && !range.overlaps(Vec3::new(x, y + 0.05, z), 1.75)
        };
        let mut accepted: Vec<[f32; 2]> = Vec::new();
        for spawn in &mut map_file.spawns {
            if is_clear(spawn.pos[0], spawn.pos[1]) {
                accepted.push(spawn.pos);
                continue;
            }
            let mut found = None;
            'search: for ring in 1..=24 {
                let r = ring as f32 * 3.5;
                for step in 0..16 {
                    let ang = step as f32 * (std::f32::consts::TAU / 16.0);
                    let cx = (spawn.pos[0] * 0.5 + ang.cos() * r).clamp(-half_w, half_w);
                    let cz = (spawn.pos[1] * 0.5 + ang.sin() * r).clamp(-half_d, half_d);
                    if accepted
                        .iter()
                        .any(|&[ax, az]| (ax - cx).hypot(az - cz) < 8.0)
                    {
                        continue;
                    }
                    if is_clear(cx, cz) {
                        found = Some([cx, cz]);
                        break 'search;
                    }
                }
            }
            if let Some(pos) = found {
                spawn.pos = pos;
                accepted.push(pos);
            }
        }
    }
    for (i, spawn) in map_file.spawns.iter().enumerate() {
        let ground_y = range.spawn_height(spawn.pos[0], spawn.pos[1]).unwrap_or(0.);
        let feet = Vec3::new(spawn.pos[0], ground_y + 0.015, spawn.pos[1]);
        if range.overlaps(feet, 1.75) {
            return Err(format!(
                "spawn {i} at ({:.2}, {:.2}, y={:.2}) overlaps solid geometry",
                spawn.pos[0], spawn.pos[1], ground_y
            ));
        }
    }

    bake_minimap(&mut map_file, &chart_solids, level, opts)?;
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
        textures_converted,
        warnings,
        unsupported,
        missing_assets,
        unknown_materials,
        wrote_output,
    })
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
    if matches!(kind, SourceKind::Gr1Map | SourceKind::Gr1Env) {
        return convert_gr1(opts, kind);
    }

    let raw = fs::read_to_string(&opts.input)
        .map_err(|e| format!("failed to read '{}': {e}", opts.input.display()))?;
    let src: SyntheticSource = serde_json::from_str(&raw).map_err(|e| {
        format!(
            "failed to parse synthetic source '{}': {e}",
            opts.input.display()
        )
    })?;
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
                return Err("source has no map id; pass --id range or --id embassy".to_owned());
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
            collision_only: false,
            material: None,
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

    let mut map_file = MapFile {
        schema: SCHEMA,
        id: crate::sim::maps::id(level).to_owned(),
        spawns,
        solids,
        scenery,
        ..MapFile::default()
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

    bake_minimap(&mut map_file, &[], level, opts)?;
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
        textures_converted: 0,
        warnings,
        unsupported,
        missing_assets,
        unknown_materials: Vec::new(),
        wrote_output,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct MinimapReport {
    pub id: String,
    pub revision_short: String,
    pub cols: u32,
    pub rows: u32,
    pub min: [f32; 2],
    pub span: [f32; 2],
    /// Cells per layer: ground, low, tree, structure.
    pub cells: [usize; 4],
    pub replaced: bool,
    pub wrote_output: bool,
}

/// Bake a minimap into an already converted `.map.json` (#137). Writes back
/// to the input unless `--output` names another file, and keeps the input's
/// compact or pretty JSON style. An existing minimap needs `--force`.
pub fn add_minimap(opts: &ConvertOptions) -> Result<MinimapReport, String> {
    let raw = fs::read(&opts.input)
        .map_err(|e| format!("failed to read '{}': {e}", opts.input.display()))?;
    let mut file: MapFile = serde_json::from_slice(&raw)
        .map_err(|e| format!("failed to parse map '{}': {e}", opts.input.display()))?;
    let level = opts
        .level_override
        .unwrap_or_else(|| crate::sim::maps::level_for_slug(&file.id));
    file.validate(level)
        .map_err(|e| format!("input failed #34 map validation: {e}"))?;
    let replaced = file.minimap.is_some();
    if replaced && !opts.force {
        return Err(format!(
            "'{}' already has a minimap (pass --force to replace it)",
            opts.input.display()
        ));
    }
    file.minimap = None;
    let baked = chart::bake(&file, &[]).ok_or("map has no geometry to chart")?;
    let grid = baked
        .decode()
        .map_err(|e| format!("baked minimap is invalid: {e}"))?;
    file.minimap = Some(baked);
    file.validate(level)
        .map_err(|e| format!("baked minimap failed validation: {e}"))?;

    let pretty = raw.iter().take_while(|b| **b != b'"').any(|b| *b == b'\n');
    let bytes = if pretty {
        serialize_map_bytes(&file)?
    } else {
        serde_json::to_vec(&file).map_err(|e| format!("failed to serialize output map: {e}"))?
    };
    let output = match opts.output.as_deref() {
        Some(output) => {
            ensure_safe_output_path(&opts.input, output, opts.force)?;
            output
        }
        None => opts.input.as_path(),
    };
    let wrote_output = !opts.dry_run;
    if wrote_output {
        write_atomic(output, &bytes)
            .map_err(|e| format!("failed to write '{}': {e}", output.display()))?;
    }
    let mut cells = [0; 4];
    for layer in grid.cells.iter().flatten() {
        cells[*layer as usize] += 1;
    }
    Ok(MinimapReport {
        id: file.id,
        revision_short: sha256_short(&bytes),
        cols: grid.size.x,
        rows: grid.size.y,
        min: grid.min.to_array(),
        span: grid.span.to_array(),
        cells,
        replaced,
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
                SourceSpawn {
                    pos: [-6., 6.],
                    yaw_deg: 0.,
                },
                SourceSpawn {
                    pos: [6., 6.],
                    yaw_deg: 0.,
                },
                SourceSpawn {
                    pos: [-6., -6.],
                    yaw_deg: 180.,
                },
                SourceSpawn {
                    pos: [6., -6.],
                    yaw_deg: 180.,
                },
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
        fs::write(&gr1_path, crate::gr1_map::build_synthetic_gr1_map_bytes()).unwrap();
        // Write a companion RSB with mixed case to exercise case-insensitive lookup + PNG export.
        fs::write(
            dir.join("Stone_Wall.RSB"),
            crate::rsb::build_synthetic_rsb_rgb565(4, 4, [180, 140, 110]),
        )
        .unwrap();
        let gr1_out = dir.join("gr1_out.map.json");
        let tex_dir = dir.join("pngs");
        let gr1_rep = convert(&ConvertOptions {
            input: gr1_path.clone(),
            output: Some(gr1_out.clone()),
            textures_out: Some(tex_dir.clone()),
            ..default_opts()
        })
        .expect("convert synthetic GR1 BeginMapv4.0 binary + RSB textures");
        assert!(gr1_rep.wrote_output);
        assert_eq!(gr1_rep.spawns, 4);
        assert!(gr1_rep.solids >= 2);
        assert_eq!(gr1_rep.scenery, 1);
        assert_eq!(gr1_rep.textures_converted, 1);
        assert!(gr1_rep.missing_assets.is_empty());
        let png_bytes = fs::read(tex_dir.join("stone_wall.png")).expect("converted PNG exists");
        assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        let info = inspect_source(&gr1_path).expect("inspect gr1 path");
        assert_eq!(info.kind, SourceKind::Gr1Map);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn converted_props_keep_their_height_and_detail_textures_keep_their_encoding() {
        let dir = temp_dir("detail");
        let input = dir.join("yard.map");
        let layout = dir.join("yard.map.json");
        let scene = dir.join("yard.glb");
        fs::write(&input, crate::gr1_map::build_synthetic_gr1_map_bytes()).unwrap();
        let opts = ConvertOptions {
            input,
            output: Some(layout.clone()),
            visual_glb_out: Some(scene.clone()),
            scale: 2.,
            ktx2: true,
            ..default_opts()
        };
        let report = convert(&ConvertOptions {
            dry_run: true,
            ..opts.clone()
        })
        .unwrap();
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.contains("yard.map") && w.contains("stone_wall.rsb"))
        );
        fs::write(dir.join("stone_wall.rsb"), b"broken").unwrap();
        let broken = convert(&ConvertOptions {
            dry_run: true,
            ..opts.clone()
        })
        .unwrap();
        assert!(
            broken
                .unsupported
                .iter()
                .any(|w| w.contains("yard.map") && w.contains("stone_wall.rsb"))
        );
        fs::write(
            dir.join("stone_wall.rsb"),
            crate::rsb::build_synthetic_rsb_rgb565(8, 8, [50, 80, 60]),
        )
        .unwrap();
        convert(&opts).unwrap();
        let file: MapFile = serde_json::from_slice(&fs::read(layout).unwrap()).unwrap();
        assert!((file.scenery[0].pos[1] - 0.4).abs() < 1e-5);
        let range = file.to_range(Level::Range).unwrap();
        let tree = range.0.iter().find(|solid| solid.name == "trunk").unwrap();
        let base = tree.pose.translation.y - tree.size.y * 0.5;
        assert!((base - file.scenery[0].pos[1]).abs() < 1e-5);
        let glb = fs::read(scene).unwrap();
        let len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let doc: serde_json::Value = serde_json::from_slice(&glb[20..20 + len]).unwrap();
        let faces = &doc["meshes"][0]["primitives"];
        assert_ne!(faces[0]["material"], faces[1]["material"]);
        let images = doc["images"].as_array().unwrap();
        assert_eq!(images.len(), 2);
        for image in images {
            assert_eq!(image["mimeType"], "image/ktx2");
            let view = &doc["bufferViews"][image["bufferView"].as_u64().unwrap() as usize];
            let start = 28 + len + view["byteOffset"].as_u64().unwrap_or(0) as usize;
            assert_eq!(&glb[start..start + 7], b"\xabKTX 20");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn alpha_masked_grass_clotheslines_and_foliage_are_passthrough_while_walls_and_windows_stay_solid()
     {
        assert!(is_passthrough_material("mp06_grass_hirez2.rsb", true));
        assert!(is_passthrough_material("mp06_alpha_1.rsb", true));
        assert!(is_passthrough_material("mp06_bigtree01.rsb", true));
        assert!(is_passthrough_material("mp06_tree_line.rsb", true));
        assert!(is_passthrough_material("mp06_roots.rsb", true));
        assert!(is_passthrough_material("mp06_lantern_fire.rsb", true));
        assert!(!is_passthrough_material("mp06_iv_truck_window.rsb", true));
        assert!(!is_passthrough_material("iron_fence.rsb", true));
        // Gappy planks and unknown masked atlases are barriers (#325).
        assert!(!is_passthrough_material("mp06_palisade.rsb", true));
        assert!(!is_passthrough_material("mp06_wood_planks.rsb", true));
        assert!(!is_passthrough_material("mp06_texset_7.rsb", true));
        assert!(!is_passthrough_material("mp06_alpha_2.rsb", true));
        assert!(!is_passthrough_material("street_sign.rsb", true));
        assert!(is_passthrough_material("mp06_alpha_1", true));
        assert!(is_passthrough_material("hedge_leaves.png", true));
        assert!(!is_passthrough_material("mp06_castle_wall_1.rsb", false));
        assert!(!is_passthrough_material("mp06_ground_detail.rsb", false));
        assert!(is_combined_tree_material("mp06_bigtree01.rsb"));
        assert!(!is_combined_tree_material("mp06_tree_line.rsb"));
        assert!(!is_combined_tree_material("mp06_grass_hirez2.rsb"));
        assert!(!is_combined_tree_material("mp06_alpha_1.rsb"));
    }

    #[test]
    fn physical_material_classifier_maps_categories_supports_overrides_and_flags_unknowns() {
        let none: Vec<(String, String)> = Vec::new();
        assert_eq!(
            classify_physical_material("terrain", Some("mp06_grass_hirez2.rsb"), &none),
            MaterialClassification {
                category: "grass",
                matched: true
            }
        );
        assert_eq!(
            classify_physical_material("ground", Some("mp06_ground_detail.rsb"), &none),
            MaterialClassification {
                category: "dirt",
                matched: true
            }
        );
        assert_eq!(
            classify_physical_material("wall", Some("mp06_castle_wall_1.rsb"), &none),
            MaterialClassification {
                category: "stone",
                matched: true
            }
        );
        assert_eq!(
            classify_physical_material("floor", Some("mp06_oldhardwood01.rsb"), &none),
            MaterialClassification {
                category: "wood",
                matched: true
            }
        );
        assert_eq!(
            classify_physical_material("prop", Some("mp06_ibeam.rsb"), &none),
            MaterialClassification {
                category: "metal",
                matched: true
            }
        );
        assert_eq!(
            classify_physical_material("truck", Some("mp06_iv_truck_window.rsb"), &none),
            MaterialClassification {
                category: "glass",
                matched: true
            }
        );
        // Opaque numbered texture atlases are flagged as unmatched for review (and never default to metal).
        assert_eq!(
            classify_physical_material("window", Some("mp06_doorwindowtrim2.rsb"), &none).category,
            "wood"
        );
        assert_eq!(
            classify_physical_material("truck", Some("mp06_iv_truck_window.rsb"), &none).category,
            "glass"
        );
        let unk = classify_physical_material("prop", Some("mp06_texset_7.rsb"), &none);
        assert!(!unk.matched);
        assert_eq!(unk.category, "stone");
        // Per-surface override wins and marks the surface matched.
        let overrides = vec![("mp06_texset_7".to_owned(), "wood".to_owned())];
        assert_eq!(
            classify_physical_material("prop", Some("mp06_texset_7.rsb"), &overrides),
            MaterialClassification {
                category: "wood",
                matched: true
            }
        );
    }

    fn default_opts() -> ConvertOptions {
        ConvertOptions::default()
    }

    fn convert_courtyard(dir: &Path, minimap: bool) -> MapFile {
        let src_path = dir.join("courtyard.fcsrc.json");
        fs::write(
            &src_path,
            serde_json::to_vec_pretty(&courtyard_fixture()).unwrap(),
        )
        .unwrap();
        let out = dir.join(format!("courtyard-{minimap}.map.json"));
        convert(&ConvertOptions {
            input: src_path,
            output: Some(out.clone()),
            minimap,
            ..default_opts()
        })
        .unwrap();
        serde_json::from_slice(&fs::read(out).unwrap()).unwrap()
    }

    #[test]
    fn conversion_bakes_a_minimap_unless_told_not_to() {
        let dir = temp_dir("minimap-default");
        let baked = convert_courtyard(&dir, true);
        let grid = baked
            .minimap
            .as_ref()
            .expect("baked by default")
            .decode()
            .unwrap();
        assert_eq!(grid.size.max_element(), chart::BAKE_RES);
        assert_eq!(
            grid.at(bevy::math::vec2(0., 0.)),
            Some(chart::Layer::Structure),
            "the wall"
        );
        assert_eq!(
            grid.at(bevy::math::vec2(10., -10.)),
            Some(chart::Layer::Tree),
            "the pine"
        );
        assert_eq!(convert_courtyard(&dir, false).minimap, None, "--no-minimap");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn add_minimap_charts_an_existing_trimesh_map_and_keeps_its_style() {
        let dir = temp_dir("minimap-add");
        let mut map = convert_courtyard(&dir, false);
        map.id = "riverbed".into();
        map.collision_mesh = Some(CollisionMesh {
            vertices: vec![
                [-30., 0., -30.],
                [-30., 0., 30.],
                [30., 0., -30.],
                [30., 0., 30.],
            ],
            indices: vec![[0, 1, 2], [2, 1, 3]],
            materials: vec![],
            tri_materials: vec![],
        });
        let compact = dir.join("riverbed.map.json");
        fs::write(&compact, serde_json::to_vec(&map).unwrap()).unwrap();
        let opts = ConvertOptions {
            input: compact.clone(),
            add_minimap: true,
            ..default_opts()
        };

        let dry = add_minimap(&ConvertOptions {
            dry_run: true,
            ..opts.clone()
        })
        .unwrap();
        assert!(!dry.wrote_output);
        assert!(
            !fs::read_to_string(&compact)
                .unwrap()
                .contains("\"minimap\"")
        );

        let report = add_minimap(&opts).unwrap();
        assert!(report.wrote_output && !report.replaced);
        assert!(
            report.span[0] > 60. && report.span[0] < 70.,
            "bounded by the mesh, not the 40 m floor box"
        );
        let raw = fs::read_to_string(&compact).unwrap();
        assert!(!raw.contains('\n'), "compact input stays compact");
        let written: MapFile = serde_json::from_str(&raw).unwrap();
        written.validate(Level::Castle).unwrap();
        let grid = written.minimap.unwrap().decode().unwrap();
        assert_eq!(
            grid.at(bevy::math::vec2(0., 0.)),
            Some(chart::Layer::Structure)
        );
        assert_eq!(
            grid.at(bevy::math::vec2(-25., 25.)),
            Some(chart::Layer::Ground),
            "trimesh ground"
        );

        let again = add_minimap(&opts).unwrap_err();
        assert!(again.contains("--force"), "{again}");
        assert!(
            add_minimap(&ConvertOptions {
                force: true,
                ..opts
            })
            .unwrap()
            .replaced
        );
        let _ = fs::remove_dir_all(dir);
    }
}
