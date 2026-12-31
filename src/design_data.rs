//! Map-owned object membership and reusable surface finishes. Deleted slots
//! remain reserved so references held by other editors never change targets.
use super::{DecalTarget, MapFile, Texture, invalid, surface_tile};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assembly {
    #[serde(default)]
    pub solids: BTreeSet<usize>,
    #[serde(default)]
    pub decorations: BTreeSet<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finish {
    pub texture: Option<Texture>,
    pub jpeg: Option<String>,
    pub roughness: f32,
    pub metallic: f32,
}

/// A primitive within one placed instance. Scene index 0 is the map's GLB.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshTarget {
    pub kind: String,
    pub index: usize,
    pub primitive: usize,
}

/// Absolute coordinates in the source primitive's local frame. Missing keys
/// retain the source value, never the value of an earlier override.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshEdit {
    pub target: MeshTarget,
    /// Half-open source triangle intervals. Keep source numbering stable.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_triangles: Vec<[usize; 2]>,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "vertices"
    )]
    pub positions: BTreeMap<usize, [f32; 3]>,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "vertices"
    )]
    pub uvs: BTreeMap<usize, [f32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roughness: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texture: Option<Texture>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jpeg: Option<String>,
}

// Internally tagged operations buffer JSON keys as strings. Convert explicitly
// so sparse maps work both over the wire and in standalone map files.
fn vertices<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<BTreeMap<usize, T>, D::Error> {
    BTreeMap::<String, T>::deserialize(d)?
        .into_iter()
        .map(|(key, value)| {
            let i = key.parse::<usize>().map_err(serde::de::Error::custom)?;
            if key != i.to_string() || i >= 1_000_000 {
                return Err(serde::de::Error::custom("Invalid mesh vertex index"));
            }
            Ok((i, value))
        })
        .collect()
}

impl MeshEdit {
    pub fn empty(&self) -> bool {
        self.positions.is_empty()
            && self.hidden_triangles.is_empty()
            && self.uvs.is_empty()
            && self.roughness.is_none()
            && self.color.is_none()
            && self.texture.is_none()
            && self.jpeg.is_none()
    }

    pub fn validate_target(&self, file: &MapFile) -> std::io::Result<()> {
        let t = &self.target;
        let known = match t.kind.as_str() {
            "detail" => file.decorations.get(t.index).is_some_and(|d| {
                !file.design.removed.decorations.contains(&t.index)
                    && (t.primitive == 0 || (d.shape == super::Shape::Culm && t.primitive == 1))
            }),
            "model" => t.index < file.models.len(),
            "scene" => t.index == 0 && file.visual_scene.is_some(),
            _ => false,
        };
        // Imported primitive and vertex counts are available to the renderer
        // only. Never allocate a dense buffer from a supplied sparse index.
        if !known || t.primitive >= 65536 {
            return Err(invalid("Invalid mesh target"));
        }
        Ok(())
    }

    fn validate(&self, file: &MapFile) -> std::io::Result<()> {
        self.validate_target(file)?;
        if self.empty()
            || self.roughness.is_some_and(|r| !(0.0..=1.0).contains(&r))
            || self.color.is_some_and(|c| c > 0xffffff)
            || (self.texture.is_some() && self.jpeg.is_some())
            || self.hidden_triangles.len() > 256
            || self
                .hidden_triangles
                .iter()
                .any(|&[start, end]| start >= end || end > 1_000_000)
            || self.hidden_triangles.windows(2).any(|w| w[0][1] > w[1][0])
            || self.positions.len() + self.uvs.len() > 1024
            || self
                .positions
                .keys()
                .chain(self.uvs.keys())
                .any(|&i| i >= 1_000_000)
            || self
                .positions
                .values()
                .flatten()
                .any(|v| !v.is_finite() || v.abs() > 4096.)
            || self
                .uvs
                .values()
                .flatten()
                .any(|v| !v.is_finite() || v.abs() > 256.)
            || serde_json::to_vec(self)?.len() > 28500
        {
            return Err(invalid("Invalid or oversized mesh override"));
        }
        if let Some(data) = &self.jpeg {
            surface_tile(data)?;
        }
        Ok(())
    }
}

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Design {
    pub objects: BTreeMap<String, Assembly>,
    pub removed: Assembly,
    pub finishes: BTreeMap<String, Finish>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mesh_edits: Vec<MeshEdit>,
}

pub fn valid_id(id: &str) -> bool {
    (1..=48).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

/// Only static structural collision boxes can be paired with
/// loose decorations. Terrain, gameplay fixtures and imported scene objects
/// have separate owners and must never be treated as compound geometry.
pub fn compound_proxy(file: &MapFile, index: usize) -> bool {
    file.solids.get(index).is_some_and(|s| {
        s.collision_only
            && !matches!(
                s.name.as_str(),
                "ground"
                    | "water"
                    | "lawn"
                    | "backstop"
                    | "board"
                    | "bank"
                    | "trunk"
                    | "moving plate"
                    | "step"
                    | "stair"
                    | "floor"
                    | "asphalt"
                    | "cobble"
                    | "gravel"
                    | "threshold"
                    | "glass"
            )
    }) && !file.scene_objects.values().any(|o| o.solid == index)
}

impl Design {
    pub fn empty(&self) -> bool {
        self == &Self::default()
    }

    pub fn validate(&self, file: &MapFile) -> std::io::Result<()> {
        if self.mesh_edits.len() > 128
            || self.mesh_edits.iter().filter(|e| e.jpeg.is_some()).count() > 12
        {
            return Err(invalid(
                "At most 128 mesh overrides and 12 custom mesh textures",
            ));
        }
        let mut targets = BTreeSet::new();
        for edit in &self.mesh_edits {
            if !targets.insert(&edit.target) {
                return Err(invalid("Duplicate mesh override"));
            }
            edit.validate(file)?;
        }
        let mut assigned = Assembly::default();
        for (id, members) in &self.objects {
            if !valid_id(id)
                || id.starts_with("solid-")
                || id.starts_with("detail-")
                || members == &Assembly::default()
            {
                return Err(invalid("Invalid assembly ID or empty assembly"));
            }
        }
        for (group, removed) in self
            .objects
            .values()
            .map(|g| (g, false))
            .chain([(&self.removed, true)])
        {
            for &i in &group.solids {
                if !(file.solids.get(i).is_some_and(|s| s.texturable())
                    || removed && compound_proxy(file, i))
                    || !assigned.solids.insert(i)
                {
                    return Err(invalid("Invalid or overlapping assembly solid"));
                }
            }
            for &i in &group.decorations {
                if !file
                    .decorations
                    .get(i)
                    .is_some_and(|d| removed || (d.sway.is_none() && d.shape != super::Shape::Culm))
                    || !assigned.decorations.insert(i)
                {
                    return Err(invalid("Invalid or overlapping assembly decoration"));
                }
            }
        }
        if self.finishes.len() > 32 {
            return Err(invalid("At most 32 shared finishes"));
        }
        for (id, f) in &self.finishes {
            if !valid_id(id)
                || f.texture.is_some() == f.jpeg.is_some()
                || ![f.roughness, f.metallic]
                    .iter()
                    .all(|v| (0.0..=1.0).contains(v))
            {
                return Err(invalid("Invalid finish"));
            }
            if let Some(data) = &f.jpeg {
                surface_tile(data)?;
            }
        }
        for d in &file.decals {
            if (d.finish.is_some() && d.pattern != super::DecalPattern::Solid)
                || self.removed.contains(d.target)
                || d.finish
                    .as_ref()
                    .is_some_and(|k| !self.finishes.contains_key(k))
                || !d.rotation_deg.is_finite()
                || !d.repeat.iter().all(|v| (0.01..=256.).contains(v))
                || !d.uv_offset.iter().all(|v| v.is_finite() && v.abs() <= 256.)
            {
                return Err(invalid("Invalid decal target, finish or UV transform"));
            }
        }
        Ok(())
    }
}
impl Assembly {
    pub fn contains(&self, target: DecalTarget) -> bool {
        match target {
            DecalTarget::Mesh { .. } => false,
            DecalTarget::Solid(i) => self.solids.contains(&i),
            DecalTarget::Decoration(i) => self.decorations.contains(&i),
        }
    }
}
pub fn once() -> [f32; 2] {
    [1.; 2]
}
pub fn is_once(v: &[f32; 2]) -> bool {
    *v == once()
}
pub fn zero(v: &f32) -> bool {
    *v == 0.
}
pub fn origin(v: &[f32; 2]) -> bool {
    *v == [0.; 2]
}
