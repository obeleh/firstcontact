//! Shared offline and authoritative map editing. Only data operations, never paths from the wire.
use crate::sim::{
    Level, Player, Range,
    maps::{MapFile, SolidData, SpawnData},
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    io,
    path::{Path, PathBuf},
};
#[path = "assembly.rs"]
pub mod assembly;
#[path = "compound.rs"]
pub mod compound;
#[cfg(feature = "client")]
#[path = "inspection.rs"]
pub mod inspection;
#[path = "landscape.rs"]
pub mod landscape;
#[path = "vicinity.rs"]
mod vicinity;
pub use vicinity::{Action, Plan, movable};
#[derive(Clone, Debug)]
pub enum UndoEntry {
    Assembly(Box<(assembly::Delta, assembly::Delta)>),
    Patch(usize, SolidData, Option<String>),
    Tile(usize, Option<String>),
    SceneObject(String, bool),
    Group(usize, usize),
    Appearance(Vec<(usize, Decoration)>),
    Transform(Vec<(usize, SolidData)>),
    Detail(Vec3, usize, usize, Vec<(usize, String)>),
    Solid,
    Scenery,
    Spawn(usize, SpawnData),
}

/// Pure, testable level-editing session backed by a `#34` `MapFile`.
/// Every mutation validates against `MapFile::to_range` so saved maps are
/// guaranteed to load identically on both client and headless server.
#[derive(Debug)]
pub struct EditorSession {
    pub level: Level,
    pub path: PathBuf,
    pub file: MapFile,
    pub history: Vec<UndoEntry>,
    next_spawn: usize,
}

impl EditorSession {
    pub fn open(level: Level, path: PathBuf) -> io::Result<Self> {
        let bytes = std::fs::read(&path)?;
        let file: MapFile = serde_json::from_slice(&bytes)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        file.validate(level)?;
        Ok(Self {
            level,
            path,
            file,
            history: Vec::new(),
            next_spawn: 0,
        })
    }

    pub fn from_map_file(level: Level, path: PathBuf, file: MapFile) -> io::Result<Self> {
        file.validate(level)?;
        Ok(Self {
            level,
            path,
            file,
            history: Vec::new(),
            next_spawn: 0,
        })
    }

    pub fn place_solid(
        &mut self,
        name: &str,
        ground_pos: Vec3,
        size: Vec3,
        yaw: f32,
        color: u32,
    ) -> io::Result<Range> {
        let rot = Quat::from_rotation_y(yaw).to_array();
        let solid = SolidData {
            name: name.to_owned(),
            pos: [ground_pos.x, ground_pos.y + size.y * 0.5, ground_pos.z],
            rot,
            size: size.to_array(),
            color,
            collision_only: false,
            material: None,
        };
        self.file.solids.push(solid);
        match self.file.to_range(self.level) {
            Ok(range) => {
                self.history.push(UndoEntry::Solid);
                Ok(range)
            }
            Err(err) => {
                self.file.solids.pop();
                Err(err)
            }
        }
    }

    pub fn place_scenery(&mut self, name: &str, ground_pos: Vec3, yaw: f32) -> io::Result<Range> {
        let rot = Quat::from_rotation_y(yaw).to_array();
        let item = SceneryData {
            name: name.to_owned(),
            pos: ground_pos.to_array(),
            rot,
            scale: [1.0, 1.0, 1.0],
        };
        self.file.scenery.push(item);
        match self.file.to_range(self.level) {
            Ok(range) => {
                self.history.push(UndoEntry::Scenery);
                Ok(range)
            }
            Err(err) => {
                self.file.scenery.pop();
                Err(err)
            }
        }
    }

    pub fn set_spawn(&mut self, pos: Vec3, yaw: f32) -> io::Result<Range> {
        if self.file.spawns.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "map has no spawn slots",
            ));
        }
        let idx = self.next_spawn % self.file.spawns.len();
        let prev = self.file.spawns[idx];
        self.file.spawns[idx] = SpawnData {
            pos: [pos.x, pos.z],
            yaw,
        };
        match self.file.to_range(self.level) {
            Ok(range) => {
                if range.overlaps(Vec3::new(pos.x, pos.y + 0.05, pos.z), 1.75) {
                    self.file.spawns[idx] = prev;
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "spawn point overlaps solid geometry",
                    ));
                }
                self.next_spawn = (idx + 1) % self.file.spawns.len();
                self.history.push(UndoEntry::Spawn(idx, prev));
                Ok(range)
            }
            Err(err) => {
                self.file.spawns[idx] = prev;
                Err(err)
            }
        }
    }

    pub fn undo(&mut self) -> io::Result<Option<Range>> {
        let Some(entry) = self.history.pop() else {
            return Ok(None);
        };
        match entry {
            UndoEntry::Assembly(pair) => pair.0.apply(&mut self.file)?,
            UndoEntry::Detail(_, plants, details, replaced) => {
                self.file.scenery.truncate(plants);
                self.file.decorations.truncate(details);
                for (i, name) in replaced {
                    self.file.scenery[i].name = name;
                }
            }
            UndoEntry::Appearance(old) => {
                for (i, prop) in old {
                    self.file.decorations[i] = prop;
                }
            }
            UndoEntry::Tile(i, old) => set_tile(&mut self.file, i, old),
            UndoEntry::SceneObject(id, removed) => {
                self.file.scene_objects.get_mut(&id).unwrap().removed = removed;
            }
            UndoEntry::Group(i, _) => self.file.solids.truncate(i),
            UndoEntry::Transform(old) => {
                for (i, part) in old {
                    self.file.solids[i] = part;
                }
            }
            UndoEntry::Patch(i, old, tile) => {
                self.file.solids[i] = old;
                set_tile(&mut self.file, i, tile);
            }
            UndoEntry::Solid => {
                self.file.solids.pop();
            }
            UndoEntry::Scenery => {
                self.file.scenery.pop();
            }
            UndoEntry::Spawn(idx, prev) => {
                if let Some(slot) = self.file.spawns.get_mut(idx) {
                    *slot = prev;
                    self.next_spawn = idx;
                }
            }
        }
        self.file.to_range(self.level).map(Some)
    }

    /// Save the validated `MapFile` atomically to `dest` and return its SHA-256 revision.
    pub fn save_to(&self, dest: &Path) -> io::Result<[u8; 32]> {
        self.file.validate(self.level)?;
        let json = serde_json::to_vec_pretty(&self.file)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let rev: [u8; 32] = <sha2::Sha256 as sha2::Digest>::digest(&json).into();
        if let Some(parent) = dest.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = dest.with_extension("map.json.tmp");
        std::fs::write(&tmp, &json)?;
        std::fs::rename(&tmp, dest)?;
        Ok(rev)
    }

    pub fn summary(&self) -> String {
        format!(
            "Map: {:?}   |   Solids: {}   |   Scenery: {}   |   Spawns: {}   |   Undo: {}",
            self.level,
            self.file.solids.len(),
            self.file.scenery.len(),
            self.file.spawns.len(),
            self.history.len()
        )
    }
}

/// Scenery is keyed by (level, revision). An unstamped second preview would
/// change collision while leaving the first preview's meshes in place.
pub fn stamp(map: &mut Range, file: &MapFile) {
    use sha2::Digest;
    map.4 = Some(sha2::Sha256::digest(serde_json::to_vec(file).unwrap()).into());
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub independent: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operation: Option<assembly::Operation>,
    pub action: Option<Action>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remove_object: Option<String>,
    pub site: Option<Vec3>,
    pub tile: Option<String>,
    pub texture_index: Option<usize>,
    pub step: Option<i8>,
    pub material: Option<String>,
    pub height_m: Option<f32>,
    pub plant: Option<String>,
    #[serde(default)]
    pub parts: Vec<Detail>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decorations: Vec<Appearance>,
    /// Change design layers. Sent on its own; broadcast as `LAYER_STEP`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<LayerAction>,
}

/// Commands on a map's named design alternatives. Edits apply to the layer
/// being shown, and each layer keeps its own undo history.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerAction {
    /// Add an alternative equal to the shared base and show it.
    Create(String),
    /// Show another alternative, or "base".
    Switch(String),
    /// Add an alternative equal to the shown layer and show it.
    Duplicate(String),
    /// Make the shown alternative the shared base.
    Promote,
}

impl LayerAction {
    /// Apply deterministically, so the server and every client reach the same bytes.
    pub fn apply(&self, file: &mut MapFile, level: Level) -> io::Result<()> {
        use crate::sim::maps::design_layers as layers;
        let mut work = file.clone();
        match self {
            Self::Create(name) => layers::create(&mut work, name, false),
            Self::Duplicate(name) => layers::create(&mut work, name, true),
            Self::Switch(name) => layers::switch(&mut work, name),
            Self::Promote => layers::promote(&mut work),
        }?;
        work.validate(level)?;
        *file = work;
        Ok(())
    }
}

/// "base" first, then every alternative by name.
pub fn layer_names(file: &MapFile) -> Vec<String> {
    crate::sim::maps::design_layers::names(file)
}

/// The layer the map shows: "base" unless an alternative is active.
pub fn active_layer(file: &MapFile) -> &str {
    crate::sim::maps::design_layers::active(file)
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Appearance {
    pub index: usize,
    pub color: Option<u32>,
    pub shape: Option<Shape>,
    pub texture: Option<Texture>,
    pub opacity: Option<f32>,
    pub flat_face: Option<crate::sim::maps::FaceAxis>,
    pub size: Option<[f32; 3]>,
}

/// A static detail that `modify` may change. Swaying growth and culms are
/// rebuilt from their plants instead.
pub fn static_detail(d: &Decoration) -> bool {
    d.sway.is_none() && d.shape != Shape::Culm
}

/// Approximate the curved stalk by short tapered sections in its local frame.
/// Allow a centimetre for sway and the difference between the two mesh LODs.
fn aim_culm(d: &Decoration, origin: Vec3, dir: Vec3, limit: f32) -> Option<f32> {
    use crate::sim::maps::culm;
    let h = d.size[1].max(0.5);
    let diameter = d.size[0].max(0.01);
    let end = dir * limit;
    if (origin + dir * (-origin.dot(dir)).clamp(0., limit)).length()
        > h * 0.55 + diameter * 0.5 + 0.01
    {
        return None;
    }
    let variant = culm::variant(d.pos);
    let mut previous = culm::spine(variant, h, 0.);
    let mut best = None;
    for step in 1..=16 {
        let next = culm::spine(variant, h, step as f32 / 16.);
        let (p, q) = crate::shot_trace::closest(origin, origin + end, previous, next);
        let distance = (p - origin).dot(dir);
        if p.distance(q) <= culm::radius(diameter, q.y / h + 0.5) + 0.01
            && distance >= 0.
            && distance < best.unwrap_or(limit)
        {
            best = Some(distance);
        }
        previous = next;
    }
    best
}

/// The nearest editable detail the view ray passes through within `limit`
/// metres, and its distance. Details never stop the collision ray, so
/// without this a pin on a new prop lands on whatever stands behind it.
pub fn aimed_detail(file: &MapFile, eye: Vec3, forward: Vec3, limit: f32) -> Option<(usize, f32)> {
    let mut best: Option<(usize, f32)> = None;
    for (i, d) in file.decorations.iter().enumerate() {
        if file.design.removed.decorations.contains(&i)
            || !(static_detail(d) || d.shape == Shape::Culm)
        {
            continue;
        }
        if let Some(t) = detail_hit(d, eye, forward, best.map_or(limit, |b| b.1)) {
            best = Some((i, t));
        }
    }
    best
}

fn detail_hit(d: &Decoration, eye: Vec3, forward: Vec3, limit: f32) -> Option<f32> {
    let rot = Quat::from_array(d.rot);
    if !rot.is_finite() || rot.length_squared() < 1e-6 {
        return None;
    }
    let inv = rot.normalize().inverse();
    let origin = inv * (eye - Vec3::from_array(d.pos));
    let dir = inv * forward;
    if d.shape == Shape::Culm {
        return aim_culm(d, origin, dir, limit);
    }
    let half = Vec3::from_array(d.size) * 0.5;
    let (mut near, mut far) = (0f32, limit);
    for axis in 0..3 {
        let (o, v, h) = (origin[axis], dir[axis], half[axis]);
        if v.abs() < 1e-8 {
            if o.abs() > h {
                return None;
            }
            continue;
        }
        let (a, b) = ((-h - o) / v, (h - o) / v);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
        if near > far {
            return None;
        }
    }
    Some(near)
}

/// A visual hit need not stop the physics ray. Recheck the requested
/// instance against its authored bounds even when another detail is closer.
fn visual_anchor(file: &MapFile, eye: Vec3, dir: Vec3, edits: &[Appearance]) -> Option<Vec3> {
    edits
        .iter()
        .filter_map(|e| {
            let d = file.decorations.get(e.index)?;
            if !static_detail(d) || file.design.removed.decorations.contains(&e.index) {
                return None;
            }
            detail_hit(d, eye, dir, 18.)
        })
        .min_by(f32::total_cmp)
        .map(|t| eye + dir * t)
}

/// Where detail edits are measured from: the aimed detail in front of the
/// hit, or the hit itself.
pub fn detail_anchor(file: &MapFile, eye: Vec3, forward: Vec3, hit: Vec3) -> Vec3 {
    aimed_detail(file, eye, forward, eye.distance(hit)).map_or(hit, |(_, t)| eye + forward * t)
}

pub fn revised_details(
    file: &MapFile,
    point: Vec3,
    edits: &[Appearance],
) -> Result<Vec<(usize, Decoration)>, String> {
    if edits.is_empty() || edits.len() > 48 {
        return Err("Select 1–48 details".into());
    }
    let mut changes = Vec::new();
    for edit in edits {
        let i = edit.index;
        let old = file.decorations.get(i).ok_or("Unknown decoration")?;
        if Vec3::from_array(old.pos).distance(point) > 6.
            || file.design.removed.decorations.contains(&i)
            || !static_detail(old)
            || changes.iter().any(|(j, _)| *j == i)
        {
            return Err("Select distinct static details within 6 m of the pin".into());
        }
        let mut next = old.clone();
        if let Some(color) = edit.color {
            if color > 0xffffff {
                return Err("Use a 24-bit RGB color".into());
            }
            next.material.color = color;
        }
        if let Some(shape) = &edit.shape {
            if *shape == Shape::Culm {
                return Err("Cannot convert to a culm".into());
            }
            next.shape = shape.clone();
        }
        if let Some(face) = edit.flat_face {
            use crate::sim::maps::Primitive;
            let source = match next.shape {
                Shape::Sphere => Primitive::Sphere,
                Shape::Cylinder => Primitive::Cylinder,
                Shape::RoundedCylinder => Primitive::RoundedCylinder,
                Shape::Half { source, .. } => source,
                _ => return Err("Choose a curved primitive for a flat cut".into()),
            };
            next.shape = Shape::Half { source, face };
        }
        if let Some(texture) = &edit.texture {
            next.material.texture = Some(texture.clone());
        }
        if let Some(alpha) = edit.opacity {
            if !(0.0..=1.0).contains(&alpha) {
                return Err("Opacity must be 0 to 1".into());
            }
            next.material.opacity = Some(alpha);
        }
        if let Some(size) = edit.size {
            if !size.iter().all(|n| (0.005..=8.).contains(n)) {
                return Err("Size must be 0.005 to 8 m".into());
            }
            next.size = size;
        }
        changes.push((i, next));
    }
    Ok(changes)
}

use crate::sim::{
    Hit,
    maps::{Decoration, DecorationMaterial, SceneryData, Shape, Texture},
};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Detail {
    shape: Shape,
    offset: [f32; 3],
    size: [f32; 3],
    color: u32,
    texture: Option<Texture>,
    opacity: Option<f32>,
    #[serde(default)]
    align_surface: bool,
    #[serde(default)]
    yaw_deg: f32,
    #[serde(default)]
    pitch_deg: f32,
    #[serde(default)]
    roll_deg: f32,
}

impl Detail {
    /// Where this part lands when pinned at `point` on a surface facing
    /// `normal`, as its centre, size and rotation.
    pub fn pose(&self, point: Vec3, normal: Vec3) -> Result<(Vec3, Quat), String> {
        let offset = Vec3::from_array(self.offset);
        if offset.length() > 8. || self.size.iter().any(|v| *v > 8.) {
            return Err("Keep details within 8 m of the pin".into());
        }
        if !self.align_surface {
            let rotation = Quat::from_euler(
                EulerRot::YXZ,
                self.yaw_deg.to_radians(),
                self.pitch_deg.to_radians(),
                self.roll_deg.to_radians(),
            );
            return Ok((point + offset, rotation));
        }
        if self.pitch_deg != 0. || self.roll_deg != 0. {
            return Err("Use yaw only on a surface-aligned part".into());
        }
        let normal = normal
            .try_normalize()
            .ok_or("Pin a surface with a normal")?;
        Ok((
            point + offset + normal * (self.size[2] * 0.5 + 0.002),
            Quat::from_rotation_arc(Vec3::Z, normal)
                * Quat::from_rotation_z(self.yaw_deg.to_radians()),
        ))
    }

    pub fn size(&self) -> Vec3 {
        Vec3::from_array(self.size)
    }
}

fn detail(
    shape: Shape,
    center: Vec3,
    size: [f32; 3],
    color: u32,
    texture: Option<Texture>,
    rotation: Quat,
) -> Decoration {
    Decoration {
        shape,
        pos: center.to_array(),
        size,
        rot: rotation.to_array(),
        texture_repeats: None,
        sway: None,
        material: DecorationMaterial {
            color,
            texture,
            roughness: 0.87,
            metallic: 0.,
            opacity: None,
            emissive: None,
        },
    }
}

impl EditorSession {
    pub fn paint(&mut self, hit: Hit, edit: Patch, map: &Range) -> Result<Range, String> {
        if edit.material.is_some()
            || edit.height_m.is_some()
            || (edit.plant.is_some() && !edit.parts.is_empty())
        {
            return Err("Choose one edit at a time".into());
        }
        let mut plants = Vec::new();
        let mut details = Vec::new();
        let mut replaced = Vec::new();
        if let Some(kind) = edit.plant {
            if matches!(kind.as_str(), "leaves" | "lower_branches" | "wide_branches") {
                if hit.name != "trunk" {
                    return Err("Pin a tree trunk for more leaves".into());
                }
                let tree = map.0.get(hit.surface).ok_or("Pin a tree trunk")?;
                let base = tree.pose.translation - Vec3::Y * tree.size.y * 0.5;
                let tree = self
                    .file
                    .scenery
                    .iter()
                    .filter(|s| matches!(s.name.as_str(), "fir" | "pine" | "birch" | "linden"))
                    .filter(|s| (Vec3::from_array(s.pos) - base).xz().length() < 0.8)
                    .min_by(|a, b| {
                        Vec3::from_array(a.pos)
                            .distance_squared(base)
                            .total_cmp(&Vec3::from_array(b.pos).distance_squared(base))
                    })
                    .ok_or("Select a planted tree trunk")?;
                let count = self
                    .file
                    .scenery
                    .iter()
                    .filter(|s| {
                        matches!(s.name.as_str(), "fir_boughs" | "birch_leaves")
                            && s.pos == tree.pos
                    })
                    .count();
                if count >= 3 {
                    return Err("This tree has three extra layers. Undo one first.".into());
                }
                let scale = match kind.as_str() {
                    "lower_branches" => vec3(1.48, 0.54, 1.31),
                    "wide_branches" => vec3(1.75, 0.86, 1.55),
                    _ => vec3(1.29, 0.80, 1.17),
                };
                let original = if tree.name == "pine" {
                    vec3(1.15, 1.25, 1.15)
                } else {
                    Vec3::ONE
                };
                plants.push(SceneryData {
                    name: if matches!(tree.name.as_str(), "birch" | "linden") {
                        "birch_leaves"
                    } else {
                        "fir_boughs"
                    }
                    .into(),
                    pos: tree.pos,
                    rot: (Quat::from_array(tree.rot)
                        * Quat::from_rotation_y(1.97 + count as f32 * 2.4))
                    .to_array(),
                    scale: (Vec3::from_array(tree.scale) * scale * original).to_array(),
                });
            } else {
                if !matches!(
                    kind.as_str(),
                    "grass" | "tall_grass" | "fern" | "ground_cover" | "shrub" | "bush" | "hedge"
                ) || hit.normal.y < 0.7
                    || !matches!(hit.name, "ground" | "lawn" | "bank" | "grass" | "terrain")
                {
                    return Err("Pin a patch of soil or lawn for planting".into());
                }
                let radius = 1.5;
                if matches!(
                    kind.as_str(),
                    "grass" | "tall_grass" | "fern" | "ground_cover"
                ) {
                    for (i, p) in self.file.scenery.iter().enumerate() {
                        if matches!(
                            p.name.as_str(),
                            "grass" | "tall_grass" | "fern" | "ground_cover"
                        ) && Vec3::from_array(p.pos).distance(hit.point) < radius
                            && p.name != kind
                        {
                            replaced.push((i, p.name.clone()));
                        }
                    }
                }
                if replaced.is_empty() {
                    let n = if matches!(kind.as_str(), "bush" | "shrub" | "hedge") {
                        1
                    } else {
                        12
                    };
                    for j in 0..n {
                        let a = (self.file.scenery.len() + j) as f32 * 2.4;
                        let pos = hit.point
                            + vec3(a.sin(), 0., a.cos()) * radius * (j as f32 / n as f32).sqrt();
                        let Some(site) = map.ray(pos + Vec3::Y * 0.6, Vec3::NEG_Y, 1.2) else {
                            continue;
                        };
                        if site.name != hit.name || site.normal.y < 0.7 {
                            continue;
                        }
                        plants.push(SceneryData {
                            name: kind.clone(),
                            pos: site.point.to_array(),
                            rot: Quat::from_rotation_y(a).to_array(),
                            scale: [1.; 3],
                        });
                    }
                }
                for &(i, _) in &replaced {
                    self.file.scenery[i].name = kind.clone();
                }
            }
        } else {
            let remaining =
                crate::sim::maps::MAX_DECORATIONS.saturating_sub(self.file.decorations.len());
            if edit.parts.len() > remaining {
                return Err(format!("Only {remaining} decoration slots available."));
            }
            for d in edit.parts {
                let (center, rotation) = d.pose(hit.point, hit.normal)?;
                let mut prop = detail(d.shape, center, d.size, d.color, d.texture, rotation);
                prop.material.opacity = d.opacity;
                details.push(prop);
            }
        }
        if replaced.is_empty() && plants.is_empty() && details.is_empty() {
            return Err("No suitable surface".into());
        }
        self.history.push(UndoEntry::Detail(
            hit.point,
            self.file.scenery.len(),
            self.file.decorations.len(),
            replaced,
        ));
        self.file.scenery.extend(plants);
        self.file.decorations.extend(details);
        match self.file.to_range(self.level) {
            Ok(mut built) => {
                stamp(&mut built, &self.file);
                Ok(built)
            }
            Err(e) => {
                let _ = self.undo();
                Err(e.to_string())
            }
        }
    }
}

fn material_color(material: &str) -> Result<u32, String> {
    Ok(match material {
        "brick" => 0x8f4a35,
        "concrete" => 0x909090,
        "wood" => 0x6a4a32,
        "metal" => 0x42484a,
        "stone" => 0x999890,
        _ => return Err("Use brick, concrete, wood, metal or stone".into()),
    })
}

pub fn editable(s: &SolidData) -> bool {
    !s.collision_only
        && matches!(
            s.name.as_str(),
            "wall"
                | "brick"
                | "concrete"
                | "wood"
                | "metal"
                | "stone"
                | "partition"
                | "facade"
                | "stucco"
        )
}

impl EditorSession {
    pub fn patch(
        &mut self,
        i: usize,
        patch: Patch,
        player: &Player,
        current: &Range,
    ) -> Result<Range, String> {
        let old = self
            .file
            .solids
            .get(i)
            .filter(|s| editable(s))
            .ok_or("Aim at a visible wall")?
            .clone();
        let mut new = old.clone();
        let reset_tile = patch.material.is_some() && self.file.surface_tiles.contains_key(&i);
        if let Some(material) = patch.material {
            new.color = material_color(&material)?;
            new.name = material;
        }
        if let Some(h) = patch.height_m {
            if !(0.25..=12.).contains(&h) || (Quat::from_array(old.rot) * Vec3::Y).y < 0.9999 {
                return Err("Use an upright wall and a height of 0.25 to 12 m".into());
            }
            new.pos[1] += (h - old.size[1]) * 0.5;
            new.size[1] = h;
        }
        if old == new && !reset_tile {
            return Err("No change to the selected wall".into());
        }
        let tile = self.file.surface_tiles.get(&i).cloned();
        if reset_tile {
            self.file.surface_tiles.remove(&i);
        }
        self.file.solids[i] = new;
        let result = self
            .file
            .to_range(self.level)
            .map_err(|e| e.to_string())
            .and_then(|mut built| {
                if patch.height_m.is_some() {
                    let blocked = |feet| matches!(built.blocker(feet, 1.75), Some(crate::sim::Blocker::Solid(j,_)) if j == i);
                    if blocked(player.feet)
                        || self.file.spawns.iter().any(|spawn| {
                            let [x, z] = spawn.pos;
                            blocked(Vec3::new(
                                x,
                                current.surface_height(x, z).unwrap_or(0.) + 0.05,
                                z,
                            ))
                        })
                    {
                        return Err("That would block the player or a spawn".into());
                    }
                }
                stamp(&mut built, &self.file);
                Ok(built)
            });
        if result.is_ok() {
            self.history.push(UndoEntry::Patch(i, old, tile))
        } else {
            self.file.solids[i] = old;
            set_tile(&mut self.file, i, tile);
        }
        result
    }
}

/// Only the authenticated, current editor may propose an operation. The server
/// raycasts the pin again and never trusts a client-supplied solid or file.
#[derive(Serialize, Deserialize)]
pub(super) struct Request {
    pub base: [u8; 32],
    pub eye: Vec3,
    pub forward: Vec3,
    pub surface: usize,
    pub patch: Option<String>,
}

/// Resolve an opted-in scene object against both the requested ID and the
/// current ray. A collision-only hit alone cannot authorize removal.
pub fn removal_target<'a>(
    file: &'a MapFile,
    world: &Range,
    id: &str,
    eye: Vec3,
    forward: Vec3,
    surface: usize,
) -> Result<&'a crate::sim::maps::SceneObject, String> {
    let object = file
        .scene_objects
        .get(id)
        .filter(|o| !o.removed && o.solid == surface)
        .ok_or("Pin the scene object you want to remove.")?;
    if !world
        .ray(eye, forward, 18.)
        .is_some_and(|hit| hit.surface == surface)
    {
        return Err("The object must be the nearest hit within 18 m. Pin again.".into());
    }
    Ok(object)
}

pub fn texture_target(
    file: &MapFile,
    eye: Vec3,
    index: Option<usize>,
    hit: Option<usize>,
) -> Result<usize, String> {
    let id = index
        .or(hit)
        .ok_or("Pin a surface or select a nearby solid ID")?;
    let solid = file
        .solids
        .get(id)
        .filter(|s| s.texturable() && !file.design.removed.solids.contains(&id))
        .ok_or("Select a visible static solid")?;
    if index.is_some() && solid.distance_to(eye) > 18. {
        return Err("Select a surface within 18 m".into());
    }
    Ok(id)
}

fn set_tile(file: &mut MapFile, i: usize, value: Option<String>) {
    if let Some(t) = value {
        file.surface_tiles.insert(i, t);
    } else {
        file.surface_tiles.remove(&i);
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Change {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    assembly: Option<assembly::Delta>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    decorations: Vec<(usize, Decoration)>,
    updates: Vec<(usize, SolidData)>,
    group: Option<(usize, usize, Vec<SolidData>)>,
    tile: Option<(usize, Option<String>)>,
    solid: Option<(usize, SolidData)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scene_object: Option<(String, bool)>,
    plants: usize,
    details: usize,
    rename: Vec<(usize, String)>,
    grow: Vec<SceneryData>,
    add: Vec<Decoration>,
    /// Peers replay the layer command itself rather than receive its result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    layer: Option<LayerAction>,
}

impl Change {
    fn layer(file: &MapFile, action: LayerAction) -> Self {
        Self {
            layer: Some(action),
            ..Self::blank(file)
        }
    }

    fn blank(file: &MapFile) -> Self {
        Self {
            assembly: None,
            decorations: vec![],
            updates: vec![],
            group: None,
            tile: None,
            solid: None,
            scene_object: None,
            plants: file.scenery.len(),
            details: file.decorations.len(),
            rename: vec![],
            grow: vec![],
            add: vec![],
            layer: None,
        }
    }

    fn capture(file: &MapFile, entry: &UndoEntry, reverse: bool) -> Result<Self, String> {
        let mut out = Self::blank(file);
        match entry {
            UndoEntry::Assembly(pair) => {
                out.assembly = Some(if reverse {
                    pair.0.clone()
                } else {
                    pair.1.clone()
                })
            }
            UndoEntry::Appearance(old) => {
                out.decorations = old
                    .iter()
                    .map(|(i, _)| (*i, file.decorations[*i].clone()))
                    .collect()
            }
            UndoEntry::SceneObject(id, _) => {
                out.scene_object = Some((id.clone(), file.scene_objects[id].removed));
            }
            UndoEntry::Tile(i, _) => out.tile = Some((*i, file.surface_tiles.get(i).cloned())),
            UndoEntry::Group(i, n) => {
                out.group = Some((*i, if reverse { *n } else { 0 }, file.solids[*i..].to_vec()))
            }
            UndoEntry::Transform(old) => {
                out.updates = old
                    .iter()
                    .map(|(i, _)| (*i, file.solids[*i].clone()))
                    .collect()
            }
            UndoEntry::Patch(i, ..) => {
                out.solid = Some((*i, file.solids[*i].clone()));
                out.tile = Some((*i, file.surface_tiles.get(i).cloned()));
            }
            UndoEntry::Detail(_, plants, details, replaced) => {
                out.plants = *plants;
                out.details = *details;
                out.rename = replaced
                    .iter()
                    .map(|(i, _)| (*i, file.scenery[*i].name.clone()))
                    .collect();
                out.grow = file.scenery[*plants..].to_vec();
                out.add = file.decorations[*details..].to_vec();
            }
            _ => return Err("Unsupported multiplayer edit".into()),
        }
        Ok(out)
    }
}

// Animated solids may have moved or rounded a coordinate by a few ULPs.
// Compare the authored rest transforms, independent of simulation time.
fn rest(map: &Range, i: usize) -> Transform {
    map.5
        .spinners
        .iter()
        .flat_map(|s| &s.solids)
        .find_map(|&(j, t)| (j == i).then_some(t))
        .unwrap_or(map.0[i].pose)
}

// An editor rebuild starts from the authored open state. Keep the exact
// swing direction and pose, including when a player stands in an open doorway.
fn preserve_doors(before: &Range, after: &mut Range) {
    for (old, new) in before.doors().iter().zip(&mut after.5.doors) {
        new.open = old.open;
        new.opening = old.opening;
        after.0[new.solid].pose = new.pose(new.open);
    }
}

pub(super) fn preserve(before: &Range, after: &mut Range) {
    use crate::sim::maps::VisualChange;
    let props = &before.5.decorations;
    let next = &after.5.decorations;
    let mut dirty: Vec<_> = (0..props.len().max(next.len()))
        .filter(|&i| props.get(i) != next.get(i))
        .collect();
    let removed = &before.5.design.removed;
    let hidden = &after.5.design.removed;
    dirty.extend(
        removed
            .decorations
            .symmetric_difference(&hidden.decorations)
            .copied(),
    );
    let marks =
        before.5.decals != after.5.decals || before.5.design.finishes != after.5.design.finishes;
    if marks {
        // A newly marked prop needs a stable near mesh and must leave any facade batch.
        for mark in before.5.decals.iter().chain(&after.5.decals) {
            if let crate::sim::maps::DecalTarget::Decoration(i) = mark.target {
                dirty.push(i);
            }
        }
    }
    dirty.sort_unstable();
    dirty.dedup();
    let solids = before.5.surface_tiles != after.5.surface_tiles
        || before.5.authored_solids != after.5.authored_solids
        || before
            .0
            .iter()
            .zip(&after.0)
            .take(before.5.authored_solids)
            .enumerate()
            .any(|(i, (a, b))| {
                (a.pose != b.pose && rest(before, i) != rest(after, i))
                    || a.size != b.size
                    || a.name != b.name
                    || a.color != b.color
            })
        || removed.solids != hidden.solids;
    let growth = before.1 != after.1;
    let objects = before.5.scene_objects != after.5.scene_objects;
    let change =
        if (growth || objects) && (marks || solids || !dirty.is_empty() || growth && objects) {
            // A checkpoint can also restore plants and imported visibility.
            None
        } else if growth {
            Some(VisualChange::Growth(
                (0..before.1.len().max(after.1.len()))
                    .filter(|&i| before.1.get(i) != after.1.get(i))
                    .collect(),
            ))
        } else if objects {
            Some(VisualChange::SceneObjects)
        } else if solids && !marks && dirty.is_empty() && after.5.decals.is_empty() {
            Some(VisualChange::Solids)
        } else if before.3 == Level::Embassy
            || dirty.iter().any(|&i| {
                props
                    .get(i)
                    .into_iter()
                    .chain(next.get(i))
                    .any(|d| !static_detail(d) || d.material.texture == Some(Texture::Pool))
            })
        {
            // Facade batches, room visibility and plant clusters are built as a unit.
            Some(if solids {
                VisualChange::Assembly
            } else {
                VisualChange::Details
            })
        } else {
            Some(VisualChange::Parts { solids, dirty })
        };
    // Texture rules and mesh overrides can affect several render layers.
    // Ask the renderer to rebuild the whole map instead of refreshing one layer.
    after.5.live_edit = change
        .filter(|_| {
            before.5.terrain == after.5.terrain
                && before.5.models == after.5.models
                && before.5.lights == after.5.lights
                && before.doors().iter().zip(after.doors()).all(|(a, b)| {
                    a.style == b.style
                        && a.painted == b.painted
                        && before.0[a.solid].color == after.0[b.solid].color
                })
                && before.5.texture_variations == after.5.texture_variations
                && before.5.design.mesh_edits == after.5.design.mesh_edits
        })
        .map(|change| (before.4, change));
    preserve_doors(before, after);
    after.set_pane_states(&before.pane_states());
    after.set_spin_states(&before.spin_states().states);
    after.2 = before.2;
}

#[cfg(feature = "client")]
pub(super) fn receive(
    file: &mut MapFile,
    level: Level,
    revision: [u8; 32],
    data: &[u8],
) -> io::Result<Range> {
    let change: Change = serde_json::from_slice(data)?;
    let world = change.install(file, level)?;
    if world.4 != Some(revision) {
        return Err(io::Error::other("Map edit out of sync. Rejoin to refresh."));
    }
    Ok(world)
}

impl Change {
    fn install(self, file: &mut MapFile, level: Level) -> io::Result<Range> {
        if let Some(action) = &self.layer {
            action.apply(file, level)?;
        } else {
            // An edit to a shown alternative leaves the shared base as it was.
            let base = crate::sim::maps::design_layers::base(file)?;
            self.apply_to(file)?;
            if let Some(base) = base {
                crate::sim::maps::design_layers::rebind(file, &base)?;
            }
        }
        let mut world = file.to_range(level)?;
        stamp(&mut world, file);
        Ok(world)
    }

    fn apply_to(self, file: &mut MapFile) -> io::Result<()> {
        if let Some(delta) = self.assembly {
            return delta.apply(file);
        }
        let change = self;
        let bad = || io::Error::other("Map edit out of sync. Rejoin to refresh.");
        if let Some((i, t)) = change.tile {
            set_tile(file, i, t);
        }
        if let Some((i, remove, put)) = change.group {
            if i.saturating_add(remove) > file.solids.len() {
                return Err(bad());
            }
            file.solids.splice(i..i + remove, put);
        }
        for (i, s) in change.updates {
            *file.solids.get_mut(i).ok_or_else(bad)? = s;
        }
        if let Some((i, solid)) = change.solid {
            *file.solids.get_mut(i).ok_or_else(bad)? = solid;
        }
        if let Some((id, removed)) = change.scene_object {
            file.scene_objects.get_mut(&id).ok_or_else(bad)?.removed = removed;
        }
        for (i, part) in change.decorations {
            *file.decorations.get_mut(i).ok_or_else(bad)? = part;
        }
        file.scenery.truncate(change.plants);
        file.decorations.truncate(change.details);
        for (i, name) in change.rename {
            file.scenery.get_mut(i).ok_or_else(bad)?.name = name;
        }
        file.scenery.extend(change.grow);
        file.decorations.extend(change.add);
        Ok(())
    }
}

#[derive(Clone)]
struct Step {
    surface: usize,
    entry: UndoEntry,
    after: Change,
}

/// Shared capacity for applied and redoable edits on one design layer.
const HISTORY_LIMIT: usize = 100;

#[derive(Default)]
pub struct Timeline {
    past: Vec<Step>,
    future: Vec<Step>,
}
pub const DELETE_STEP: i8 = -2;

enum Transition {
    Delete(Vec<Step>),
    New,
    Back,
    Forward,
}
impl Timeline {
    // Work in a private map until all validation, player checks and wire limits pass.
    fn stage(
        &self,
        s: &mut EditorSession,
        world: &Range,
        player: &Player,
        req: &Request,
    ) -> Result<(Range, Step, Transition), String> {
        let patch: Option<Patch> = req
            .patch
            .as_deref()
            .map(serde_json::from_str)
            .transpose()
            .map_err(|e| e.to_string())?;
        if patch.as_ref().is_some_and(|p| p.layer.is_some()) {
            return Err("Layer changes cannot be previewed".into());
        }
        let step = patch.as_ref().and_then(|p| p.step);
        if step == Some(1) {
            let next = self.future.last().ok_or("Nothing to redo")?.clone();
            let built = next
                .after
                .clone()
                .install(&mut s.file, s.level)
                .map_err(|e| e.to_string())?;
            return Ok((built, next, Transition::Forward));
        }
        if patch.is_none() || matches!(step, Some(-1 | DELETE_STEP)) {
            let prev = self.past.last().ok_or("Nothing to undo")?.clone();
            if patch.is_none()
                && (prev.surface != req.surface
                    || matches!(&prev.entry,UndoEntry::Detail(point,..) if !world.ray(req.eye,req.forward,250.).is_some_and(|h|h.point.distance(*point)<0.05)))
            {
                return Err("The latest edit belongs to another pin.".into());
            }
            s.history.push(prev.entry.clone());
            let mut built = s
                .undo()
                .map_err(|e| e.to_string())?
                .ok_or("Nothing to undo")?;
            stamp(&mut built, &s.file);
            let transition = if step == Some(DELETE_STEP) {
                Transition::Delete(self.without_current(&s.file, &prev)?)
            } else {
                Transition::Back
            };
            return Ok((built, prev, transition));
        }
        let patch = patch.unwrap();
        let built = if let Some(operation) = patch.operation {
            if let assembly::Operation::RemoveCompound { components }
            | assembly::Operation::LevelCompound { components, .. } = &operation
                && components.iter().any(|component| {
                    s.file
                        .solids
                        .get(component.solid)
                        .is_none_or(|solid| solid.distance_to(req.eye) > compound::REACH)
                })
            {
                return Err("Inspect components within 24 m of the camera".into());
            }
            if let assembly::Operation::Replace { id, .. } = &operation
                && s.file.scene_objects.get(id).is_some_and(|o| !o.removed)
            {
                removal_target(&s.file, world, id, req.eye, req.forward, req.surface)?;
            }
            let before: MapFile =
                serde_json::from_slice(&serde_json::to_vec(&s.file).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            operation.edit(&mut s.file)?;
            let built = s.file.to_range(s.level).map_err(|e| e.to_string())?;
            let back = assembly::Delta::between(&s.file, &before);
            let forward = assembly::Delta::between(&before, &s.file);
            if serde_json::to_vec(&back).map_err(|e| e.to_string())?.len() > 29500 {
                return Err("Undo exceeds transfer limit. Split this edit.".into());
            }
            s.history
                .push(UndoEntry::Assembly(Box::new((back, forward))));
            built
        } else if let Some(id) = patch.remove_object {
            removal_target(&s.file, world, &id, req.eye, req.forward, req.surface)?;
            s.file.scene_objects.get_mut(&id).unwrap().removed = true;
            s.history.push(UndoEntry::SceneObject(id, false));
            s.file.to_range(s.level).map_err(|e| e.to_string())?
        } else if let Some(action) = patch.action {
            let site = patch.site.ok_or("Preview the site first")?;
            let plan = s.plan(world, req.eye, req.forward, &action, Some(site))?;
            if plan.site.distance(site) > 0.01 {
                return Err("Object moved. Preview again.".into());
            }
            if plan.indices.is_empty() {
                s.history
                    .push(UndoEntry::Group(plan.start, plan.parts.len()));
                s.file.solids.extend(plan.parts);
            } else {
                let old = plan
                    .indices
                    .into_iter()
                    .zip(plan.parts)
                    .map(|(i, part)| (i, std::mem::replace(&mut s.file.solids[i], part)))
                    .collect();
                s.history.push(UndoEntry::Transform(old));
            }
            s.file.to_range(s.level).map_err(|e| e.to_string())?
        } else if let Some(tile) = patch.tile {
            let hit = world
                .ray(req.eye, req.forward, 250.)
                .filter(|h| h.surface == req.surface)
                .map(|h| h.surface);
            let id = texture_target(&s.file, req.eye, patch.texture_index, hit)?;
            let old = s.file.surface_tiles.insert(id, tile);
            s.history.push(UndoEntry::Tile(id, old));
            s.file.to_range(s.level).map_err(|e| e.to_string())?
        } else {
            let hit = world.ray(req.eye, req.forward, 250.);
            let visual = visual_anchor(&s.file, req.eye, req.forward, &patch.decorations);
            // A visual-only selection intentionally drops the backing collider.
            if hit.map_or(usize::MAX, |h| h.surface) != req.surface
                && !(req.surface == usize::MAX && visual.is_some())
            {
                return Err("Surface changed. Pin again.".into());
            }
            if !patch.decorations.is_empty() {
                let anchor = visual
                    .or_else(|| hit.map(|h| detail_anchor(&s.file, req.eye, req.forward, h.point)))
                    .ok_or("Pin a detail within 18 m or a surface first")?;
                let changes = revised_details(&s.file, anchor, &patch.decorations)?;
                let old = changes
                    .into_iter()
                    .map(|(i, v)| (i, std::mem::replace(&mut s.file.decorations[i], v)))
                    .collect();
                s.history.push(UndoEntry::Appearance(old));
                s.file.to_range(s.level).map_err(|e| e.to_string())?
            } else {
                let hit = hit.ok_or("Pin a surface first")?;
                if patch.plant.is_some() || !patch.parts.is_empty() {
                    s.paint(hit, patch, world)?
                } else {
                    s.patch(hit.surface, patch, player, world)?
                }
            }
        };
        let entry = s.history.pop().ok_or("No change")?;
        let after = Change::capture(&s.file, &entry, false)?;
        Ok((
            built,
            Step {
                surface: req.surface,
                entry,
                after,
            },
            Transition::New,
        ))
    }
    // Replay later deltas on a private copy. Rebuild their inverse values so
    // undoing a later edit cannot resurrect the deleted edit.
    fn without_current(&self, file: &MapFile, removed: &Step) -> Result<Vec<Step>, String> {
        if self.future.is_empty() {
            return Ok(vec![]);
        }
        let mut replay: MapFile =
            serde_json::from_slice(&serde_json::to_vec(file).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        let mut future = self.future.clone();
        let solids = removed
            .after
            .group
            .as_ref()
            .map_or(0, |(_, _, parts)| parts.len());
        let dependent = "A later edit uses this object. Delete that edit first.";
        let shift = |i: &mut usize, start: usize, count: usize| -> Result<(), String> {
            if *i >= start {
                if *i < start + count {
                    return Err(dependent.into());
                }
                *i -= count;
            }
            Ok(())
        };
        if removed.after.assembly.is_some() || future.iter().any(|s| s.after.assembly.is_some()) {
            return Err("Undo dependent object edits before deleting history".into());
        }
        for step in future.iter_mut().rev() {
            let c = &mut step.after;
            c.plants = replay.scenery.len();
            c.details = replay.decorations.len();
            let solid = |i: &mut usize| shift(i, file.solids.len(), solids);
            if let Some((i, _)) = &mut c.tile {
                solid(i)?;
            }
            step.entry = match &step.entry {
                UndoEntry::Group(_, n) => {
                    let start = replay.solids.len();
                    c.group.as_mut().ok_or(dependent)?.0 = start;
                    UndoEntry::Group(start, *n)
                }
                UndoEntry::Tile(..) => {
                    let i = c.tile.as_ref().ok_or(dependent)?.0;
                    UndoEntry::Tile(i, replay.surface_tiles.get(&i).cloned())
                }
                UndoEntry::SceneObject(id, _) => {
                    let old = replay.scene_objects.get(id).ok_or(dependent)?.removed;
                    UndoEntry::SceneObject(id.clone(), old)
                }
                UndoEntry::Patch(..) => {
                    let (i, _) = c.solid.as_mut().ok_or(dependent)?;
                    solid(i)?;
                    UndoEntry::Patch(
                        *i,
                        replay.solids[*i].clone(),
                        replay.surface_tiles.get(i).cloned(),
                    )
                }
                UndoEntry::Transform(_) => {
                    let mut old = vec![];
                    for (i, _) in &mut c.updates {
                        solid(i)?;
                        old.push((*i, replay.solids[*i].clone()));
                    }
                    UndoEntry::Transform(old)
                }
                UndoEntry::Appearance(_) => {
                    let mut old = vec![];
                    for (i, _) in &mut c.decorations {
                        shift(i, file.decorations.len(), removed.after.add.len())?;
                        old.push((*i, replay.decorations[*i].clone()));
                    }
                    UndoEntry::Appearance(old)
                }
                UndoEntry::Detail(point, ..) => {
                    let mut old = vec![];
                    for (i, _) in &mut c.rename {
                        shift(i, file.scenery.len(), removed.after.grow.len())?;
                        old.push((*i, replay.scenery[*i].name.clone()));
                    }
                    UndoEntry::Detail(*point, c.plants, c.details, old)
                }
                _ => return Err(dependent.into()),
            };
            c.clone().apply_to(&mut replay).map_err(|e| e.to_string())?;
        }
        Ok(future)
    }

    fn commit(&mut self, step: Step, transition: Transition) {
        match transition {
            Transition::Delete(future) => {
                self.past.pop();
                self.future = future;
                return;
            }
            Transition::Back => {
                self.past.pop();
                self.future.push(step);
                return;
            }
            Transition::Forward => {
                self.future.pop();
            }
            Transition::New => self.future.clear(),
        }
        if self.past.len() >= HISTORY_LIMIT {
            self.past.remove(0);
        }
        self.past.push(step);
    }
}

/// How an accepted edit moved the shared timeline, as sent to every client.
pub const NEW_STEP: i8 = 0;
/// A design layer command: the shown layer, its pins and its history changed.
pub const LAYER_STEP: i8 = 2;

/// Revisions an edit may still be based on: older ones are kept only while
/// every later change left existing solid, detail and plant IDs in place.
const STABLE_BASES: usize = 32;

/// Several admins can edit one live map together. They share one timeline,
/// so undo and redo step through everyone's changes in order.
#[derive(Default)]
pub struct Live {
    editors: std::collections::BTreeSet<u64>,
    timeline: Timeline,
    last: std::collections::HashMap<u64, std::time::Instant>,
    stable: std::collections::VecDeque<[u8; 32]>,
    /// History of each layer not shown, with the hash of the map it was left
    /// on. It returns only if the layer comes back unchanged, because a
    /// shared edit in between can move the layer's own slots.
    shelved: std::collections::BTreeMap<String, ([u8; 32], Timeline)>,
}

/// Hash the shown map without its layers.
fn view_hash(file: &mut MapFile) -> Result<[u8; 32], String> {
    use sha2::Digest;
    let layers = file.layers.take();
    let bytes = serde_json::to_vec(file).map_err(|e| e.to_string());
    file.layers = layers;
    Ok(sha2::Sha256::digest(bytes?).into())
}

/// The undo history to carry across a layer command.
struct Turn {
    from: String,
    left: [u8; 32],
    to: String,
    arrived: [u8; 32],
    /// A promotion keeps the same map, so its history carries over.
    promote: bool,
}

enum Pending {
    Timeline(Box<Step>, Transition),
    Layer(Turn),
}

impl Live {
    fn turn(&mut self, t: Turn) {
        if t.promote {
            self.shelved.remove(&t.to);
            return;
        }
        let past = std::mem::take(&mut self.timeline);
        self.shelved.insert(t.from, (t.left, past));
        if let Some((hash, timeline)) = self.shelved.remove(&t.to)
            && hash == t.arrived
        {
            self.timeline = timeline;
        }
    }
}

impl Live {
    pub fn editing(&self, id: u64) -> bool {
        self.editors.contains(&id)
    }

    pub fn active(&self) -> bool {
        !self.editors.is_empty()
    }

    /// Drop editors who left or lost admin. The session ends with the last one.
    pub fn retain(&mut self, keep: impl Fn(u64) -> bool) {
        self.editors.retain(|id| keep(*id));
        self.last.retain(|id, _| self.editors.contains(id));
        if self.editors.is_empty() {
            *self = Self::default();
        }
    }

    pub fn toggle(&mut self, admin: bool, id: u64, command: &str) -> Result<String, String> {
        if !admin {
            return Err("Only server admins can enable map editing.".into());
        }
        let others = self.editors.iter().filter(|e| **e != id).count();
        match command {
            "/edit off all" if self.active() => {
                *self = Self::default();
                Ok("ended live editing for every admin".into())
            }
            "/edit off all" => Err("Nobody is editing.".into()),
            "/edit on" | "/edit" if !self.editing(id) => {
                self.editors.insert(id);
                Ok(match others {
                    0 => "enabled live editing (F7). Changes last until the map reloads".into(),
                    1 => "joined live editing (F7) with 1 other admin".into(),
                    n => format!("joined live editing (F7) with {n} other admins"),
                })
            }
            "/edit off" | "/edit" if self.editing(id) => {
                self.retain(|e| e != id);
                Ok(if others == 0 {
                    "disabled live editing".into()
                } else {
                    "left live editing".into()
                })
            }
            "/edit on" => Err("You are already editing.".into()),
            "/edit off" => {
                Err("You are not editing. Use /edit off all to end it for everyone.".into())
            }
            _ => Err("Use /edit on, /edit off or /edit off all.".into()),
        }
    }

    /// Apply one editor's request. Returns the change for every client and
    /// how it moved the shared timeline (`NEW_STEP`, 1, -1 or `DELETE_STEP`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply(
        &mut self,
        editor: u64,
        req: Request,
        world: &mut Range,
        revision: &mut [u8; 32],
        bytes: &mut std::sync::Arc<[u8]>,
        player: &Player,
        occupants: impl Iterator<Item = Vec3>,
    ) -> Result<(Vec<u8>, i8), String> {
        let parsed = req
            .patch
            .as_deref()
            .map(serde_json::from_str::<Patch>)
            .transpose()
            .map_err(|e| e.to_string())?;
        let layer = match &parsed {
            Some(p) if p.layer.is_some() => {
                let mut rest = serde_json::to_value(p).map_err(|e| e.to_string())?;
                if let Some(fields) = rest.as_object_mut() {
                    fields.remove("layer");
                    fields.remove("independent");
                }
                if rest != serde_json::to_value(Patch::default()).map_err(|e| e.to_string())? {
                    return Err("Change layers on their own".into());
                }
                p.layer.clone()
            }
            _ => None,
        };
        let stepping = layer.is_some() || parsed.as_ref().is_none_or(|p| p.step.is_some());
        // The network dispatcher requires an active admin grant. Only an
        // explicit designer camera may supply an eye away from that player.
        let independent = self.editing(editor) && parsed.as_ref().is_some_and(|p| p.independent);
        if req.base != *revision {
            // Undo, redo and layer changes act on the newest map, so they must see it.
            if stepping || independent || parsed.as_ref().is_some_and(|p| p.operation.is_some()) {
                return Err("Another admin changed the map. Check the history and retry.".into());
            }
            if !self.stable.contains(&req.base) {
                return Err("Stale pin. Select again.".into());
            }
        }
        if self
            .last
            .get(&editor)
            .is_some_and(|at| at.elapsed() < std::time::Duration::from_millis(300))
        {
            return Err("Please wait a moment between edits.".into());
        }
        self.last.insert(editor, std::time::Instant::now());
        if !req.eye.is_finite()
            || !req.forward.is_normalized()
            || req.eye.abs().max_element() > crate::sim::maps::MAX_COORD
            || (self.active()
                && !independent
                && layer.is_none()
                && req.eye.distance(player.feet) > 4.)
        {
            return Err("Stand near the pin's original viewpoint.".into());
        }

        let mut file: MapFile = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let before = counts(&file);
        let (mut built, file, change, moved, pending) = if let Some(action) = layer {
            let from = active_layer(&file).to_owned();
            let left = view_hash(&mut file)?;
            action
                .apply(&mut file, world.3)
                .map_err(|e| e.to_string())?;
            let built = file.to_range(world.3).map_err(|e| e.to_string())?;
            let turn = Turn {
                from,
                left,
                to: active_layer(&file).to_owned(),
                arrived: view_hash(&mut file)?,
                promote: matches!(action, LayerAction::Promote),
            };
            let change = Change::layer(&file, action);
            (built, file, change, LAYER_STEP, Pending::Layer(turn))
        } else {
            let base = crate::sim::maps::design_layers::base(&file).map_err(|e| e.to_string())?;
            let mut s = EditorSession::from_map_file(world.3, PathBuf::new(), file)
                .map_err(|e| e.to_string())?;
            let (built, step, transition) = self.timeline.stage(&mut s, world, player, &req)?;
            // Keep the shared base as it was under the edited alternative.
            if let Some(base) = base {
                crate::sim::maps::design_layers::rebind(&mut s.file, &base)
                    .map_err(|e| e.to_string())?;
            }
            let moved = match transition {
                Transition::New => NEW_STEP,
                Transition::Forward => 1,
                Transition::Back => -1,
                Transition::Delete(_) => DELETE_STEP,
            };
            let change = if matches!(transition, Transition::Back | Transition::Delete(_)) {
                Change::capture(&s.file, &step.entry, true)?
            } else {
                step.after.clone()
            };
            (
                built,
                s.file,
                change,
                moved,
                Pending::Timeline(Box::new(step), transition),
            )
        };
        let affected = if let Some((i, _, parts)) = &change.group {
            *i..*i + parts.len()
        } else if let Some((i, _)) = &change.solid {
            *i..*i + 1
        } else {
            0..0
        };
        let restored = change
            .scene_object
            .as_ref()
            .and_then(|(id, removed)| (!removed).then(|| file.scene_objects[id].solid));
        let compound = change.assembly.as_ref();
        // A layer change can rebuild anything, like a compound edit.
        let rebuilt = compound.is_some() || change.layer.is_some();
        // Check every moved/re-enabled collider. A floor that is already
        // under a player must neither mask an overlap nor veto a distant edit.
        let changed: Vec<_> = if rebuilt {
            preserve_doors(world, &mut built);
            built
                .0
                .iter()
                .enumerate()
                .filter_map(|(i, s)| {
                    (!s.disabled
                        && world.0.get(i).is_none_or(|old| {
                            old.disabled
                                || (old.pose != s.pose && rest(world, i) != rest(&built, i))
                                || old.size != s.size
                        }))
                    .then_some(i)
                })
                .collect()
        } else {
            vec![]
        };
        if (rebuilt || !affected.is_empty() || !change.updates.is_empty() || restored.is_some())
            && occupants.chain(std::iter::once(player.feet)).any(|p| {
                (world.5.terrain != built.5.terrain
                    && built
                        .5
                        .terrain
                        .as_ref()
                        .is_some_and(|t| t.overlaps_capsule(p, 1.75, crate::sim::PLAYER_RADIUS))
                    && !world
                        .5
                        .terrain
                        .as_ref()
                        .is_some_and(|t| t.overlaps_capsule(p, 1.75, crate::sim::PLAYER_RADIUS)))
                    || changed.iter().any(|&i| built.solid_overlaps(i, p, 1.75))
                    || restored.is_some_and(|i| built.solid_overlaps(i, p, 1.75))
                    || matches!(built.blocker(p, 1.75), Some(crate::sim::Blocker::Solid(j, _))
                        if affected.contains(&j) || change.updates.iter().any(|(i, _)| *i == j))
            })
        {
            return Err("That would block a player.".into());
        }
        let data = serde_json::to_vec(&change).map_err(|e| e.to_string())?;
        let layout = serde_json::to_vec(&file).map_err(|e| e.to_string())?;
        if (self.active() && data.len() > 30000) || layout.len() > super::map_join::MAX_BYTES {
            return Err("Edit exceeds map transfer limit".into());
        }
        use sha2::Digest;
        let next: [u8; 32] = sha2::Sha256::digest(&layout).into();
        if next == *revision {
            return Err("No change".into());
        }
        // Pins taken on another layer may name other objects, even with equal counts.
        if !rebuilt && keeps_ids(before, counts(&file)) {
            if self.stable.len() == STABLE_BASES {
                self.stable.pop_front();
            }
            self.stable.push_back(*revision);
        } else {
            self.stable.clear();
        }
        match pending {
            Pending::Timeline(step, transition) => self.timeline.commit(*step, transition),
            Pending::Layer(turn) => self.turn(turn),
        }
        *revision = next;
        *bytes = layout.into();
        built.4 = Some(*revision);
        preserve(world, &mut built);
        *world = built;
        Ok((data, moved))
    }
}

/// Solid, detail and plant counts. Edits only append to or change these
/// lists in place, so a shorter list is the only way an ID can change meaning.
pub fn counts(file: &MapFile) -> [usize; 3] {
    [
        file.solids.len(),
        file.decorations.len(),
        file.scenery.len(),
    ]
}

pub fn keeps_ids(before: [usize; 3], after: [usize; 3]) -> bool {
    before.iter().zip(after).all(|(b, a)| a >= *b)
}

/// Build only the local render world. No timeline, player, disk or link changes.
#[cfg(feature = "client")]
pub fn preview(
    session: &EditorSession,
    world: &Range,
    player: &Player,
    eye: Vec3,
    dir: Vec3,
    surface: usize,
    patch: &Patch,
) -> Result<Range, String> {
    preview_map(session, world, player, eye, dir, surface, patch).map(|(range, _)| range)
}

#[cfg(feature = "client")]
pub fn preview_map(
    session: &EditorSession,
    world: &Range,
    player: &Player,
    eye: Vec3,
    dir: Vec3,
    surface: usize,
    patch: &Patch,
) -> Result<(Range, MapFile), String> {
    let bytes = serde_json::to_vec(&session.file).map_err(|e| e.to_string())?;
    let mut copy = EditorSession::from_map_file(
        session.level,
        PathBuf::new(),
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let req = Request {
        base: world.4.unwrap_or_default(),
        eye,
        forward: dir,
        surface,
        patch: Some(serde_json::to_string(patch).map_err(|e| e.to_string())?),
    };
    let (mut preview, _, _) = Timeline::default().stage(&mut copy, world, player, &req)?;
    stamp(&mut preview, &copy.file);
    preserve(world, &mut preview);
    Ok((preview, copy.file))
}

impl Live {
    #[allow(clippy::too_many_arguments)]
    pub fn offline(
        &mut self,
        session: &mut EditorSession,
        world: &mut Range,
        player: &Player,
        eye: Vec3,
        dir: Vec3,
        surface: usize,
        edit: Option<Patch>,
    ) -> Result<(), String> {
        let mut bytes = serde_json::to_vec(&session.file)
            .map_err(|e| e.to_string())?
            .into();
        let mut revision = world.4.unwrap_or_default();
        let request = Request {
            base: revision,
            eye,
            forward: dir,
            surface,
            patch: edit
                .map(|p| serde_json::to_string(&p))
                .transpose()
                .map_err(|e| e.to_string())?,
        };
        self.last.clear();
        self.apply(
            0,
            request,
            world,
            &mut revision,
            &mut bytes,
            player,
            std::iter::empty(),
        )?;
        // F6's separate append-only undo stack cannot safely pop a group from F7.
        session.history.clear();
        session.file = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prop(pos: Vec3, size: [f32; 3], rot: Quat) -> Decoration {
        detail(Shape::Box, pos, size, 0x808080, None, rot)
    }

    #[test]
    fn timeline_retains_the_latest_100_edits_through_undo_and_redo() {
        let mut timeline = Timeline::default();
        let after = Change::blank(&crate::sim::maps::fixture(Level::Range));
        for surface in 1..=101 {
            timeline.commit(
                Step {
                    surface,
                    entry: UndoEntry::Solid,
                    after: after.clone(),
                },
                Transition::New,
            );
        }
        for surface in (2..=101).rev() {
            let step = timeline.past.last().unwrap().clone();
            assert_eq!(step.surface, surface);
            timeline.commit(step, Transition::Back);
        }
        assert!(timeline.past.is_empty());
        for surface in 2..=101 {
            let step = timeline.future.last().unwrap().clone();
            assert_eq!(step.surface, surface);
            timeline.commit(step, Transition::Forward);
        }
        assert!(timeline.future.is_empty());
        assert_eq!(timeline.past.len(), 100);
    }

    #[test]
    fn door_checkpoint_preserves_motion_and_follows_layer_history() {
        use serde_json::json;
        let level = Level::Range;
        let mut peer = crate::sim::maps::fixture(level);
        let original = peer.doors[0];
        let mut target = peer.clone();
        target.doors[0].style = Some(crate::sim::maps::DoorStyle::Planked);
        target.doors[0].color = 0x905330;
        target.doors[0].painted = !original.painted;
        let finish = target.doors[0];
        target.doors[0].locked = !original.locked;
        assert!(assembly::restore(&peer, &target).is_err());
        target.doors[0] = finish;
        target.doors[0].hinge[0] += 0.1;
        assert!(assembly::restore(&peer, &target).is_err());

        let mut world = peer.to_range(level).unwrap();
        stamp(&mut world, &peer);
        let mut revision = world.4.unwrap();
        let mut bytes = serde_json::to_vec(&peer).unwrap().into();
        let mut live = Live::default();
        live.toggle(true, 7, "/edit on").unwrap();
        // Swing away from the starting pose, then reverse direction.
        world.use_door(0);
        world.swing_doors(&[]);
        world.use_door(0);
        let pose = world.0[world.doors()[0].solid].pose;
        let opening = world.doors()[0].opening;
        let mut apply = |peer: &mut MapFile, patch: serde_json::Value| {
            live.last.clear();
            let req = Request {
                base: revision,
                eye: Vec3::Y,
                forward: Vec3::NEG_Z,
                surface: usize::MAX,
                patch: Some(patch.to_string()),
            };
            let old = peer.doors[0];
            let (delta, _) = live
                .apply(
                    7,
                    req,
                    &mut world,
                    &mut revision,
                    &mut bytes,
                    &Player::default(),
                    std::iter::empty(),
                )
                .unwrap();
            let observed = serde_json::from_slice::<Change>(&delta)
                .unwrap()
                .install(peer, level)
                .unwrap();
            assert_eq!(observed.4, Some(revision));
            assert_eq!(serde_json::to_vec(peer).unwrap(), &bytes[..]);
            let door = &world.doors()[0];
            assert_eq!(door.opening, opening);
            assert_eq!(world.0[door.solid].pose, pose);
            assert_eq!(world.0[door.solid].color, peer.doors[0].color);
            assert_eq!(door.painted, peer.doors[0].painted);
            assert_eq!(door.style, peer.doors[0].style);
            if old != peer.doors[0] {
                assert!(world.5.live_edit.is_none(), "refresh the door renderer");
            }
        };
        apply(
            &mut peer,
            json!({"layer":LayerAction::Create("Oak".into())}),
        );
        let mut checkpoint = peer.clone();
        checkpoint.doors[0] = finish;
        let op = assembly::restore(&peer, &checkpoint).unwrap();
        apply(&mut peer, json!({"operation":op}));
        assert_eq!(peer.doors[0], finish);
        apply(&mut peer, json!({"step":-1}));
        assert_eq!(peer.doors[0], original);
        apply(&mut peer, json!({"step":1}));
        assert_eq!(peer.doors[0], finish);
        apply(
            &mut peer,
            json!({"layer":LayerAction::Switch("base".into())}),
        );
        assert_eq!(peer.doors[0], original);
        apply(
            &mut peer,
            json!({"layer":LayerAction::Switch("Oak".into())}),
        );
        assert_eq!(peer.doors[0], finish);
    }

    #[test]
    fn texture_edits_refresh_all_layers_and_round_trip_through_live_history() {
        use serde_json::json;
        let level = Level::Range;
        let mut peer = crate::sim::maps::fixture(level);
        let mut world = peer.to_range(level).unwrap();
        stamp(&mut world, &peer);
        let mut revision = world.4.unwrap();
        let initial = revision;
        let mut bytes = serde_json::to_vec(&peer).unwrap().into();
        let mut live = Live::default();
        live.toggle(true, 7, "/edit on").unwrap();
        let mut apply = |patch: serde_json::Value| {
            live.last.clear();
            let req = Request {
                base: revision,
                eye: Vec3::Y,
                forward: Vec3::NEG_Z,
                surface: usize::MAX,
                patch: Some(patch.to_string()),
            };
            let (delta, _) = live.apply(
                7,
                req,
                &mut world,
                &mut revision,
                &mut bytes,
                &Player::default(),
                std::iter::empty(),
            )?;
            let observed = serde_json::from_slice::<Change>(&delta)
                .unwrap()
                .install(&mut peer, level)
                .unwrap();
            assert_eq!(observed.4, Some(revision));
            assert_eq!(observed.5.texture_variations, world.5.texture_variations);
            assert!(
                world.5.live_edit.is_none(),
                "must rebuild terrain and palettes"
            );
            Ok::<_, String>(revision)
        };
        let set = |rule| json!({"operation":{"kind":"texture_variation","rule":rule}});
        let first = apply(set(json!({"texture":"soil","stochastic":true}))).unwrap();
        assert_ne!(first, initial);
        assert!(apply(set(json!({"texture":"soil","wang":true,"stochastic":true}))).is_err());
        let second = apply(set(json!({"texture":"soil","wang":true}))).unwrap();
        assert_ne!(second, first);
        assert_eq!(apply(json!({"step":-1})).unwrap(), first);
        assert_eq!(apply(json!({"step":1})).unwrap(), second);
        assert_eq!(
            apply(json!({"operation":{"kind":"remove_texture_variation","texture":"soil"}}))
                .unwrap(),
            initial
        );
        assert_eq!(apply(json!({"step":-1})).unwrap(), second);
    }

    #[test]
    fn live_removal_preserves_solid_indices_and_replays_for_late_joiners() {
        let level = Level::Range;
        let mut file = crate::sim::maps::fixture(level);
        let solid = file.solids.len();
        let id = "woodpile-100";
        let other_id = "woodpile-101";
        file.visual_scene = Some("country.glb".into());
        for (i, key) in [id, other_id].into_iter().enumerate() {
            file.solids.push(SolidData {
                name: "wood".into(),
                pos: [i as f32 * 2., 0.675, -3.],
                rot: Quat::IDENTITY.to_array(),
                size: [1., 1.35, 1.],
                color: 0x594937,
                collision_only: true,
                material: None,
            });
            file.scene_objects.insert(
                key.into(),
                crate::sim::maps::SceneObject {
                    solid: solid + i,
                    label: "Log pile".into(),
                    removed: false,
                },
            );
        }
        let mut world = file.to_range(level).unwrap();
        let solid_count = world.0.len();
        let mut bytes: std::sync::Arc<[u8]> = serde_json::to_vec(&file).unwrap().into();
        stamp(&mut world, &file);
        let mut revision = world.4.unwrap();
        let original = revision;
        let player = Player::default();
        let eye = vec3(0., 1.1, 0.);
        let aim = Vec3::NEG_Z;
        let feet = vec3(0., 0.04, -3.);
        let solid_hit = |map: &Range| map.ray(eye, aim, 18.).is_some_and(|h| h.surface == solid);
        assert!(solid_hit(&world));
        assert!(world.solid_overlaps(solid, feet, 1.75));
        let mut live = Live::default();
        live.toggle(true, 7, "/edit on").unwrap();
        let mut apply = |patch: Patch, occupants: Option<Vec3>| {
            live.last.clear();
            let req = Request {
                base: revision,
                eye,
                forward: aim,
                surface: solid,
                patch: Some(serde_json::to_string(&patch).unwrap()),
            };
            let (delta, step) = live.apply(
                7,
                req,
                &mut world,
                &mut revision,
                &mut bytes,
                &player,
                occupants.into_iter(),
            )?;
            let observed = serde_json::from_slice::<Change>(&delta)
                .unwrap()
                .install(&mut file, level)
                .unwrap();
            let late_map: MapFile = serde_json::from_slice(&bytes).unwrap();
            let late = late_map.to_range(level).unwrap();
            assert_eq!(observed.4, Some(revision));
            assert_eq!(late.5.scene_objects, observed.5.scene_objects);
            assert_eq!(observed.5.scene_objects, world.5.scene_objects);
            assert!(matches!(
                world.5.live_edit,
                Some((_, crate::sim::maps::VisualChange::SceneObjects))
            ));
            for map in [&world, &observed, &late] {
                assert_eq!(map.0.len(), solid_count);
                assert!(!map.0[solid + 1].disabled);
                let present = matches!(step, -1 | DELETE_STEP);
                assert_eq!(solid_hit(map), present);
                assert_eq!(map.solid_overlaps(solid, feet, 1.75), present);
                assert_eq!(map.overlaps(feet, 1.75), present);
                assert_eq!(map.0[solid].disabled, !present);
            }
            Ok::<_, String>(revision)
        };
        let remove = |key: &str| Patch {
            remove_object: Some(key.into()),
            ..default()
        };
        let step = |direction| Patch {
            step: Some(direction),
            ..default()
        };
        assert!(
            apply(remove(other_id), None)
                .unwrap_err()
                .contains("Pin the scene object")
        );
        assert_ne!(apply(remove(id), None).unwrap(), original);
        assert!(
            apply(remove(id), None)
                .unwrap_err()
                .contains("Pin the scene object")
        );
        assert!(
            apply(step(-1), Some(feet))
                .unwrap_err()
                .contains("block a player")
        );
        assert_eq!(apply(step(-1), None).unwrap(), original);
        assert_ne!(apply(step(1), None).unwrap(), original);
        assert_eq!(apply(step(DELETE_STEP), None).unwrap(), original);
    }

    #[test]
    fn a_pin_through_a_new_prop_measures_detail_edits_from_the_prop() {
        let mut file = MapFile::default();
        // A thin turned panel 5 m ahead and a statue 3 m ahead, both in the ray.
        file.decorations.push(prop(
            vec3(0., 1., -5.),
            [1., 1., 0.05],
            Quat::from_rotation_y(0.6),
        ));
        file.decorations
            .push(prop(vec3(0., 1., -3.), [0.6, 2., 0.6], Quat::IDENTITY));
        let mut grass = prop(vec3(0., 1., -2.), [1.; 3], Quat::IDENTITY);
        grass.sway = Some(crate::sim::maps::Sway::Stem);
        file.decorations.push(grass);
        let eye = vec3(0., 1., 0.);
        let (i, t) = aimed_detail(&file, eye, Vec3::NEG_Z, 40.).unwrap();
        assert_eq!(
            i, 1,
            "the nearest static detail wins and foliage is skipped"
        );
        assert!((t - 2.7).abs() < 1e-4);
        // The wall behind is 12 m away: the prop is out of reach from there.
        let wall = vec3(0., 1., -12.);
        let anchor = detail_anchor(&file, eye, Vec3::NEG_Z, wall);
        assert!(anchor.distance(vec3(0., 1., -2.7)) < 1e-4);
        assert!(revised_details(&file, wall, &[appearance(1)]).is_err());
        assert!(revised_details(&file, anchor, &[appearance(1)]).is_ok());
        // A hit in front of every prop keeps the hit.
        assert_eq!(
            detail_anchor(&file, eye, Vec3::NEG_Z, vec3(0., 1., -1.)),
            vec3(0., 1., -1.)
        );
        assert_eq!(aimed_detail(&file, eye, Vec3::X, 40.), None);
        let selected = [appearance(0)];
        let behind = visual_anchor(&file, eye, Vec3::NEG_Z, &selected).unwrap();
        assert!((behind.z + 5.).abs() < 0.1);
        assert!(visual_anchor(&file, eye, Vec3::X, &selected).is_none());
        assert!(visual_anchor(&file, eye + Vec3::Z * 14., Vec3::NEG_Z, &selected).is_none());
    }

    #[test]
    fn temple_bamboo_against_the_sky_can_be_pinned_tinted_and_undone() {
        use serde_json::json;
        let level = Level::Castle;
        let file: MapFile =
            serde_json::from_slice(include_bytes!("../assets/maps/temple.map.json")).unwrap();
        let mut map = file.to_range(level).unwrap();
        // Captured at the Temple grove, looking up between three neighbouring stems.
        let eye = vec3(-72.83456, 2.082356, -5.4815);
        let dir = vec3(0.8192995, 0.573075, 0.01825313);
        assert!(map.ray(eye, dir, 250.).is_none());
        let (index, t) = aimed_detail(&file, eye, dir, 250.).unwrap();
        assert_eq!(index, 9718);
        assert!(aimed_detail(&file, eye, dir, 7.).is_none());
        let anchor = eye + dir * t;
        let original = file.decorations.clone();
        let mut session = EditorSession::from_map_file(level, PathBuf::new(), file).unwrap();
        let mut live = Live::default();
        for patch in [
            json!({"operation":{"kind":"mesh","edit":{
                "target":{"kind":"detail","index":index,"primitive":1},
                "positions":{"3":[0.1,0.2,0.3]},"uvs":{"5":[0.4,0.5]},"color":0xe2ffd4
            }}}),
            json!({"step":-1}),
        ] {
            let undo = patch.get("step").is_some();
            live.offline(
                &mut session,
                &mut map,
                &Player::default(),
                eye,
                dir,
                usize::MAX,
                Some(serde_json::from_value(patch).unwrap()),
            )
            .unwrap();
            assert_eq!(session.file.decorations, original);
            assert!(map.5.live_edit.is_none());
            assert_eq!(session.file.design.mesh_edits, map.5.design.mesh_edits);
            let edits = &session.file.design.mesh_edits;
            if undo {
                assert!(edits.is_empty());
            } else {
                assert_eq!(edits.len(), 1);
                assert_eq!(edits[0].target.index, index);
                assert_eq!(edits[0].positions[&3], [0.1, 0.2, 0.3]);
                assert_eq!(edits[0].uvs[&5], [0.4, 0.5]);
                assert!(map.ray(eye, dir, 250.).is_none());
            }
        }
        let mut edit = appearance(index);
        edit.shape = Some(Shape::Box);
        assert!(revised_details(&session.file, anchor, &[edit]).is_err());
    }

    fn appearance(index: usize) -> Appearance {
        Appearance {
            index,
            color: Some(0xff0000),
            shape: None,
            texture: None,
            opacity: None,
            flat_face: None,
            size: None,
        }
    }

    /// Two alternatives each add an object, then the shared base adds one
    /// after both. Every switch reaches peers and late joiners byte for byte.
    #[test]
    fn design_layers_keep_local_slots_apart_from_later_shared_additions() {
        use serde_json::json;
        let level = Level::Range;
        let mut peer = crate::sim::maps::fixture(level);
        let original = serde_json::to_vec(&peer).unwrap();
        let mut world = peer.to_range(level).unwrap();
        stamp(&mut world, &peer);
        let mut revision = world.4.unwrap();
        let mut bytes: std::sync::Arc<[u8]> = original.clone().into();
        let mut live = Live::default();
        live.toggle(true, 7, "/edit on").unwrap();
        let mut steps = vec![];
        let mut apply = |peer: &mut MapFile, patch: serde_json::Value| {
            let mut patch = patch;
            patch["independent"] = json!(true);
            live.last.clear();
            let req = Request {
                base: revision,
                eye: Vec3::Y,
                forward: Vec3::NEG_Z,
                surface: usize::MAX,
                patch: Some(patch.to_string()),
            };
            let (delta, step) = live.apply(
                7,
                req,
                &mut world,
                &mut revision,
                &mut bytes,
                &Player::default(),
                std::iter::empty(),
            )?;
            let observed = serde_json::from_slice::<Change>(&delta)
                .unwrap()
                .install(peer, level)
                .unwrap();
            assert_eq!(observed.4, Some(revision));
            assert_eq!(serde_json::to_vec(peer).unwrap(), &bytes[..]);
            let late: MapFile = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(serde_json::to_vec(&late).unwrap(), &bytes[..]);
            late.validate(level).unwrap();
            steps.push(step);
            Ok::<_, String>(step)
        };
        let layer = |action: LayerAction| json!({ "layer": action });
        let solid = |x: f32| json!({"name":"wood","pos":[x,0.5,-9.],"rot":[0,0,0,1],"size":[0.5,1,0.5],"color":0x6a4a32});
        let detail = |x: f32| {
            json!({"shape":"box","pos":[x,1.2,-9.],"rot":[0,0,0,1],"size":[0.3,0.3,0.3],
                "material":{"color":123,"roughness":0.8,"metallic":0}})
        };
        let create = |id: &str, x: f32| json!({"operation":{"kind":"create","id":id,"solids":[solid(x)],"decorations":[detail(x)]}});
        let n = peer.solids.len();
        let d = peer.decorations.len();
        // The object's members, as the solid and detail positions they hold.
        let at = |f: &MapFile, id: &str| {
            f.design.objects.get(id).map(|o| {
                let s: Vec<_> = o.solids.iter().map(|&i| f.solids[i].pos[0]).collect();
                let t: Vec<_> = o
                    .decorations
                    .iter()
                    .map(|&i| f.decorations[i].pos[0])
                    .collect();
                (s, t)
            })
        };
        let placed = |x: f32| Some((vec![x], vec![x]));

        apply(&mut peer, layer(LayerAction::Create("Shed A".into()))).unwrap();
        apply(&mut peer, create("a", 1.)).unwrap();
        apply(&mut peer, layer(LayerAction::Create("Shed B".into()))).unwrap();
        assert_eq!(
            at(&peer, "a"),
            None,
            "a new alternative starts from the base"
        );
        apply(&mut peer, create("b", 2.)).unwrap();
        assert_eq!((peer.solids.len(), peer.decorations.len()), (n + 1, d + 1));
        // Each alternative keeps its own history while the base is unchanged.
        apply(&mut peer, layer(LayerAction::Switch("Shed A".into()))).unwrap();
        assert_eq!(at(&peer, "a"), placed(1.));
        apply(&mut peer, json!({"step":-1})).unwrap();
        assert_eq!(at(&peer, "a"), None);
        apply(&mut peer, json!({"step":1})).unwrap();
        assert_eq!(at(&peer, "a"), placed(1.));
        assert_eq!(at(&peer, "b"), None);
        // A shared addition after both alternatives takes the slots they used.
        apply(&mut peer, layer(LayerAction::Switch("base".into()))).unwrap();
        assert_eq!((peer.solids.len(), peer.decorations.len()), (n, d));
        assert!(
            apply(&mut peer, json!({"step":-1})).is_err(),
            "the base has no history"
        );
        apply(&mut peer, create("shared", 3.)).unwrap();
        assert_eq!(layer_names(&peer), ["base", "Shed A", "Shed B"]);
        for (name, own, other) in [("Shed A", "a", "b"), ("Shed B", "b", "a")] {
            apply(&mut peer, layer(LayerAction::Switch(name.into()))).unwrap();
            assert_eq!(active_layer(&peer), name);
            assert_eq!(at(&peer, "shared"), placed(3.));
            assert_eq!(at(&peer, own), placed(if own == "a" { 1. } else { 2. }));
            assert_eq!(peer.solids[n].pos[0], 3., "shared slot stays put");
            assert_eq!(at(&peer, other), None);
            assert_eq!((peer.solids.len(), peer.decorations.len()), (n + 2, d + 2));
            // The base moved under this layer, so its old steps no longer apply.
            assert!(apply(&mut peer, json!({"step":-1})).is_err());
        }
        // Local edits stay local: a change to a shared object in B leaves the base alone.
        apply(
            &mut peer,
            json!({"operation":{"kind":"transform","id":"shared","translation":[0,0,1],
            "yaw_deg":0,"scale":1}}),
        )
        .unwrap();
        apply(&mut peer, layer(LayerAction::Switch("base".into()))).unwrap();
        assert_eq!(peer.solids[n].pos[2], -9.);
        apply(&mut peer, layer(LayerAction::Switch("Shed B".into()))).unwrap();
        assert_eq!(peer.solids[n].pos[2], -8.);
        // Undo and redo follow B's own history after an unchanged return.
        apply(&mut peer, json!({"step":-1})).unwrap();
        assert_eq!(peer.solids[n].pos[2], -9.);
        apply(&mut peer, json!({"step":1})).unwrap();
        // Promote B: its object joins the base and A rebuilds on top of it.
        apply(&mut peer, layer(LayerAction::Promote)).unwrap();
        assert_eq!(active_layer(&peer), "base");
        assert_eq!(at(&peer, "b"), placed(2.));
        apply(&mut peer, layer(LayerAction::Switch("Shed A".into()))).unwrap();
        assert_eq!(at(&peer, "a"), placed(1.));
        assert_eq!(at(&peer, "b"), placed(2.));
        assert_eq!(peer.solids[n].pos[2], -8.);
        assert!(apply(&mut peer, layer(LayerAction::Switch("Shed A".into()))).is_err());
        assert!(apply(&mut peer, layer(LayerAction::Switch("Shed B".into()))).is_err());
        assert!(apply(&mut peer, json!({"layer":{"create":"x"},"step":1})).is_err());
        // Duplicate copies the shown alternative.
        apply(&mut peer, layer(LayerAction::Duplicate("Shed C".into()))).unwrap();
        assert_eq!(at(&peer, "a"), placed(1.));
        apply(&mut peer, layer(LayerAction::Switch("base".into()))).unwrap();
        assert_eq!(at(&peer, "a"), None);
        assert_eq!(steps.iter().filter(|&&s| s == LAYER_STEP).count(), 12);
        let layered: MapFile = serde_json::from_slice(&bytes).unwrap();
        assert!(layered.layers.is_some());
        assert_eq!(layer_names(&layered), ["base", "Shed A", "Shed C"]);
    }

    #[test]
    fn only_a_shorter_list_breaks_older_ids() {
        assert!(keeps_ids([3, 4, 5], [3, 4, 5]));
        assert!(keeps_ids([3, 4, 5], [9, 4, 6]));
        assert!(!keeps_ids([3, 4, 5], [2, 9, 9]));
        assert!(!keeps_ids([3, 4, 5], [3, 4, 4]));
    }
}
