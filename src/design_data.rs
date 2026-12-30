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

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Design {
    pub objects: BTreeMap<String, Assembly>,
    pub removed: Assembly,
    pub finishes: BTreeMap<String, Finish>,
}

pub fn valid_id(id: &str) -> bool {
    (1..=48).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

/// Only static, upright structural collision boxes can be paired with
/// loose decorations. Terrain, gameplay fixtures and imported scene objects
/// have separate owners and must never be treated as compound geometry.
pub fn compound_proxy(file: &MapFile, index: usize) -> bool {
    file.solids.get(index).is_some_and(|s| {
        s.collision_only
            && s.rot[0] == 0.
            && s.rot[2] == 0.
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
                    .is_some_and(|d| d.sway.is_none() && d.shape != super::Shape::Culm)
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
