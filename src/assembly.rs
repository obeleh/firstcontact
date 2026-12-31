//! Compound edits are planned on a private map. Only changed slots travel
//! over the wire, and the same slot format is used for the inverse.
use super::*;
use crate::sim::maps::{
    DecalData, DecalTarget, Texture, TextureVariation,
    design_data::{Assembly, Finish, MeshEdit, valid_id},
    design_layers::FieldChanges,
};
use std::collections::BTreeMap;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    Landscape {
        changes: Box<landscape::Landscape>,
    },
    Mesh {
        edit: MeshEdit,
    },
    Restore {
        delta: Box<Delta>,
    },
    RemoveCompound {
        components: Vec<compound::Component>,
    },
    LevelCompound {
        components: Vec<compound::Component>,
        top_m: f32,
    },
    Group {
        id: String,
        members: Assembly,
    },
    Ungroup {
        id: String,
    },
    Delete {
        id: String,
    },
    Create {
        id: String,
        #[serde(default)]
        solids: Vec<SolidData>,
        #[serde(default)]
        decorations: Vec<Decoration>,
    },
    Replace {
        id: String,
        #[serde(default)]
        solids: Vec<SolidData>,
        #[serde(default)]
        decorations: Vec<Decoration>,
    },
    Transform {
        id: Option<String>,
        ids: Option<Vec<String>>,
        translation: [f32; 3],
        yaw_deg: f32,
        scale: f32,
        duplicate_as: Option<String>,
    },
    Dress {
        id: String,
        decorations: Vec<Decoration>,
        decals: Vec<DecalData>,
    },
    Decal {
        index: Option<usize>,
        value: Option<DecalData>,
    },
    TextureVariation {
        rule: TextureVariation,
    },
    RemoveTextureVariation {
        texture: Texture,
    },
    Finish {
        id: String,
        value: Option<Finish>,
    },
}

pub fn object(file: &MapFile, id: &str) -> Result<Assembly, String> {
    if let Some(group) = file.design.objects.get(id) {
        return Ok(group.clone());
    }
    let mut group = Assembly::default();
    let index = |prefix| {
        id.strip_prefix(prefix)
            .and_then(|v| v.parse::<usize>().ok())
            .ok_or("Unknown object")
    };
    let target = if id.starts_with("solid-") {
        let i = index("solid-")?;
        group.solids.insert(i);
        DecalTarget::Solid(i)
    } else {
        let i = index("detail-")?;
        group.decorations.insert(i);
        DecalTarget::Decoration(i)
    };
    if file.design.removed.contains(target)
        || file.design.objects.values().any(|g| g.contains(target))
    {
        return Err("Object removed or already grouped".into());
    }
    Ok(group)
}

fn check(file: &MapFile, g: &Assembly) -> Result<(), String> {
    if g.solids.len() + g.decorations.len() == 0 {
        return Err("Empty object".into());
    }
    if g.solids.iter().any(|&i| {
        !file.solids.get(i).is_some_and(movable) || file.design.removed.solids.contains(&i)
    }) || g.decorations.iter().any(|&i| {
        !file.decorations.get(i).is_some_and(static_detail)
            || file.design.removed.decorations.contains(&i)
    }) {
        return Err("Use existing movable solids and static decorations".into());
    }
    Ok(())
}

fn register(file: &mut MapFile, id: String, g: Assembly) -> Result<(), String> {
    if !valid_id(&id)
        || file.design.objects.contains_key(&id)
        || file.scene_objects.get(&id).is_some_and(|o| !o.removed)
    {
        return Err("Choose a new object ID".into());
    }
    check(file, &g)?;
    file.design.objects.insert(id, g);
    Ok(())
}

fn append(
    file: &mut MapFile,
    solids: Vec<SolidData>,
    details: Vec<Decoration>,
) -> Result<Assembly, String> {
    if !solids.iter().all(movable) || !details.iter().all(static_detail) {
        return Err("Use static primitives".into());
    }
    let a = file.solids.len();
    let b = file.decorations.len();
    file.solids.extend(solids);
    file.decorations.extend(details);
    Ok(Assembly {
        solids: (a..file.solids.len()).collect(),
        decorations: (b..file.decorations.len()).collect(),
    })
}

impl Operation {
    pub fn edit(self, f: &mut MapFile) -> Result<(), String> {
        match self {
            Self::Landscape { changes } => changes.edit(f)?,
            Self::Mesh { edit } => {
                edit.validate_target(f).map_err(|e| e.to_string())?;
                let edits = &mut f.design.mesh_edits;
                let slot = edits.iter().position(|old| old.target == edit.target);
                if edit.empty() {
                    edits.swap_remove(slot.ok_or("No mesh override to clear")?);
                } else if let Some(i) = slot {
                    edits[i] = edit;
                } else {
                    edits.push(edit);
                }
            }
            Self::Restore { delta } => {
                if delta
                    .solids
                    .put
                    .iter()
                    .any(|(i, s)| !movable(s) || f.solids.get(*i).is_some_and(|s| !movable(s)))
                    || f.solids.iter().skip(delta.solids.len).any(|s| !movable(s))
                    || delta.details.put.iter().any(|(i, d)| {
                        !static_detail(d)
                            || f.decorations.get(*i).is_some_and(|d| !static_detail(d))
                    })
                    || f.decorations
                        .iter()
                        .skip(delta.details.len)
                        .any(|d| !static_detail(d))
                {
                    return Err("Checkpoint would change protected geometry".into());
                }
                // Leave already removed proxies alone during unrelated restores.
                if delta.removed.as_ref().is_some_and(|next| {
                    next.solids
                        .symmetric_difference(&f.design.removed.solids)
                        .any(|&i| f.solids.get(i).is_some_and(|s| !movable(s)))
                }) {
                    return Err("Checkpoint changes protected geometry".into());
                }
                delta.apply(f).map_err(|e| e.to_string())?;
            }
            Self::RemoveCompound { components } => compound::edit(f, components, None)?,
            Self::LevelCompound { components, top_m } => {
                compound::edit(f, components, Some(top_m))?
            }
            Self::Group { id, members } => register(f, id, members)?,
            Self::Ungroup { id } => {
                f.design.objects.remove(&id).ok_or("Unknown assembly")?;
            }
            Self::Delete { id } => {
                remove(f, &id)?;
            }
            Self::Create {
                id,
                solids,
                decorations,
            } => {
                let group = append(f, solids, decorations)?;
                register(f, id, group)?;
            }
            Self::Replace {
                id,
                solids,
                decorations,
            } => {
                let name = if let Some(scene) = f.scene_objects.get_mut(&id).filter(|s| !s.removed)
                {
                    // The timeline has verified the named collision hit.
                    scene.removed = true;
                    id.clone()
                } else if f.design.objects.contains_key(&id) {
                    remove(f, &id)?;
                    id.clone()
                } else {
                    remove(f, &id)?;
                    format!("replacement-{id}")
                };
                let group = append(f, solids, decorations)?;
                register(f, name, group)?;
            }
            Self::Transform {
                id,
                ids,
                translation,
                yaw_deg,
                scale,
                duplicate_as,
            } => {
                let ids = match (id, ids) {
                    (Some(id), None) => vec![id],
                    (None, Some(ids)) if (1..=128).contains(&ids.len()) => ids,
                    _ => return Err("Supply either id or 1 to 128 distinct ids".into()),
                };
                let mut g = Assembly::default();
                for id in ids {
                    let part = object(f, &id)?;
                    check(f, &part)?;
                    if !g.solids.is_disjoint(&part.solids)
                        || !g.decorations.is_disjoint(&part.decorations)
                    {
                        return Err("Select each member only once".into());
                    }
                    g.solids.extend(part.solids);
                    g.decorations.extend(part.decorations);
                }
                if !(0.1..=4.).contains(&scale) || !yaw_deg.is_finite() {
                    return Err("Invalid rotation or scale".into());
                }
                let pivot = g
                    .solids
                    .iter()
                    .map(|&i| Vec3::from(f.solids[i].pos))
                    .chain(
                        g.decorations
                            .iter()
                            .map(|&i| Vec3::from(f.decorations[i].pos)),
                    )
                    .sum::<Vec3>()
                    / (g.solids.len() + g.decorations.len()) as f32;
                let turn = Quat::from_rotation_y(yaw_deg.to_radians());
                let pose = |p: &mut [f32; 3], r: &mut [f32; 4], size: &mut [f32; 3]| {
                    *p =
                        (pivot + Vec3::from(translation) + turn * (Vec3::from(*p) - pivot) * scale)
                            .into();
                    *r = (turn * Quat::from_array(*r)).normalize().to_array();
                    *size = size.map(|v| v * scale);
                };
                let group = if let Some(name) = duplicate_as {
                    let solids = g.solids.iter().map(|&i| f.solids[i].clone()).collect();
                    let details = g
                        .decorations
                        .iter()
                        .map(|&i| f.decorations[i].clone())
                        .collect();
                    let copy = append(f, solids, details)?;
                    let mut marks = Vec::new();
                    for d in &f.decals {
                        let mut mark = d.clone();
                        mark.target = match d.target {
                            DecalTarget::Mesh { .. } => continue,
                            DecalTarget::Solid(i) => {
                                let Some((_, &j)) =
                                    g.solids.iter().zip(&copy.solids).find(|(a, _)| **a == i)
                                else {
                                    continue;
                                };
                                DecalTarget::Solid(j)
                            }
                            DecalTarget::Decoration(i) => {
                                let Some((_, &j)) = g
                                    .decorations
                                    .iter()
                                    .zip(&copy.decorations)
                                    .find(|(a, _)| **a == i)
                                else {
                                    continue;
                                };
                                DecalTarget::Decoration(j)
                            }
                        };
                        marks.push(mark);
                    }
                    f.decals.extend(marks);
                    for (&a, &b) in g.solids.iter().zip(&copy.solids) {
                        if let Some(tile) = f.surface_tiles.get(&a).cloned() {
                            f.surface_tiles.insert(b, tile);
                        }
                    }
                    register(f, name, copy.clone())?;
                    copy
                } else {
                    g
                };
                for &i in &group.solids {
                    let s = &mut f.solids[i];
                    pose(&mut s.pos, &mut s.rot, &mut s.size);
                }
                for &i in &group.decorations {
                    let d = &mut f.decorations[i];
                    pose(&mut d.pos, &mut d.rot, &mut d.size);
                }
                for d in &mut f.decals {
                    if group.contains(d.target) {
                        d.size = d.size.map(|v| v * scale);
                        d.offset = d.offset.map(|v| v * scale);
                    }
                }
            }
            Self::Dress {
                id,
                decorations,
                decals,
            } => {
                if !(1..=64).contains(&(decorations.len() + decals.len())) {
                    return Err("Supply 1 to 64 details and marks".into());
                }
                if !decorations.is_empty() {
                    let group = append(f, vec![], decorations)?;
                    register(f, id, group)?;
                }
                f.decals.extend(decals);
            }
            Self::Decal { index, value } => match (index, value) {
                (None, Some(d)) => f.decals.push(d),
                (Some(i), Some(d)) => *f.decals.get_mut(i).ok_or("Unknown decal")? = d,
                (Some(i), None) if i < f.decals.len() => {
                    f.decals.remove(i);
                }
                _ => return Err("Unknown decal".into()),
            },
            Self::TextureVariation { rule } => {
                let rules = &mut f.texture_variations;
                if let Some(old) = rules.iter_mut().find(|r| r.texture == rule.texture) {
                    *old = rule;
                } else {
                    rules.push(rule);
                }
            }
            Self::RemoveTextureVariation { texture } => {
                let i = f
                    .texture_variations
                    .iter()
                    .position(|r| r.texture == texture)
                    .ok_or("No authored variation for this texture")?;
                f.texture_variations.remove(i);
            }
            Self::Finish { id, value } => {
                if let Some(finish) = value {
                    f.design.finishes.insert(id, finish);
                } else {
                    f.design.finishes.remove(&id).ok_or("Unknown finish")?;
                }
            }
        }
        Ok(())
    }
}

fn remove(f: &mut MapFile, id: &str) -> Result<(), String> {
    let group = object(f, id)?;
    check(f, &group)?;
    f.design.objects.remove(id);
    remove_members(f, group);
    Ok(())
}

pub(super) fn remove_members(f: &mut MapFile, group: Assembly) {
    f.decals.retain(|d| !group.contains(d.target));
    f.surface_tiles.retain(|i, _| !group.solids.contains(i));
    f.design
        .mesh_edits
        .retain(|e| e.target.kind != "detail" || !group.decorations.contains(&e.target.index));
    f.design.removed.solids.extend(group.solids);
    f.design.removed.decorations.extend(group.decorations);
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Slots<T> {
    len: usize,
    put: Vec<(usize, T)>,
}
impl<T: Clone + PartialEq> Slots<T> {
    fn between(a: &[T], b: &[T]) -> Self {
        Self {
            len: b.len(),
            put: b
                .iter()
                .enumerate()
                .filter(|(i, v)| a.get(*i) != Some(*v))
                .map(|(i, v)| (i, v.clone()))
                .collect(),
        }
    }
    fn apply(self, to: &mut Vec<T>) -> io::Result<()> {
        to.truncate(self.len);
        for (i, v) in self.put {
            if i == to.len() {
                to.push(v);
            } else {
                *to.get_mut(i)
                    .ok_or_else(|| io::Error::other("Missing edit slot"))? = v;
            }
        }
        if to.len() != self.len {
            return Err(io::Error::other("Missing edit slot"));
        }
        Ok(())
    }
}
fn diff<K: Ord + Clone, V: PartialEq + Clone>(
    a: &BTreeMap<K, V>,
    b: &BTreeMap<K, V>,
) -> BTreeMap<K, Option<V>> {
    a.keys()
        .chain(b.keys())
        .filter(|k| a.get(*k) != b.get(*k))
        .map(|k| (k.clone(), b.get(k).cloned()))
        .collect()
}
fn update<K: Ord, V>(map: &mut BTreeMap<K, V>, values: BTreeMap<K, Option<V>>) {
    for (k, v) in values {
        if let Some(v) = v {
            map.insert(k, v);
        } else {
            map.remove(&k);
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Delta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    models: Option<Slots<crate::sim::maps::MapModel>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lights: Option<Slots<crate::sim::maps::MapLight>>,
    #[serde(default, skip_serializing_if = "FieldChanges::is_empty")]
    door_colors: FieldChanges<u32>,
    #[serde(default, skip_serializing_if = "FieldChanges::is_empty")]
    door_style: FieldChanges<Option<crate::sim::maps::DoorStyle>>,
    #[serde(default, skip_serializing_if = "FieldChanges::is_empty")]
    door_painted: FieldChanges<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    terrain: Option<landscape::TerrainDelta>,
    solids: Slots<SolidData>,
    details: Slots<Decoration>,
    marks: Slots<DecalData>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    variations: Option<Slots<TextureVariation>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mesh_edits: Option<Slots<MeshEdit>>,
    objects: BTreeMap<String, Option<Assembly>>,
    removed: Option<Assembly>,
    finishes: BTreeMap<String, Option<Finish>>,
    tiles: BTreeMap<usize, Option<String>>,
    plants: Slots<crate::sim::maps::SceneryData>,
    visibility: BTreeMap<String, bool>,
}
impl Delta {
    pub fn between(a: &MapFile, b: &MapFile) -> Self {
        Self {
            models: (a.models != b.models).then(|| Slots::between(&a.models, &b.models)),
            lights: (a.lights != b.lights).then(|| Slots::between(&a.lights, &b.lights)),
            door_colors: FieldChanges::between(&a.doors, &b.doors, |door| door.color),
            door_style: FieldChanges::between(&a.doors, &b.doors, |door| door.style),
            door_painted: FieldChanges::between(&a.doors, &b.doors, |door| door.painted),
            terrain: landscape::TerrainDelta::between(a, b),
            plants: Slots::between(&a.scenery, &b.scenery),
            visibility: b
                .scene_objects
                .iter()
                .filter(|(k, v)| {
                    a.scene_objects
                        .get(*k)
                        .is_some_and(|o| o.removed != v.removed)
                })
                .map(|(k, v)| (k.clone(), v.removed))
                .collect(),
            solids: Slots::between(&a.solids, &b.solids),
            details: Slots::between(&a.decorations, &b.decorations),
            marks: Slots::between(&a.decals, &b.decals),
            variations: (a.texture_variations != b.texture_variations)
                .then(|| Slots::between(&a.texture_variations, &b.texture_variations)),
            mesh_edits: (a.design.mesh_edits != b.design.mesh_edits)
                .then(|| Slots::between(&a.design.mesh_edits, &b.design.mesh_edits)),
            objects: diff(&a.design.objects, &b.design.objects),
            removed: (a.design.removed != b.design.removed).then(|| b.design.removed.clone()),
            finishes: diff(&a.design.finishes, &b.design.finishes),
            tiles: diff(&a.surface_tiles, &b.surface_tiles),
        }
    }
    pub fn apply(self, f: &mut MapFile) -> io::Result<()> {
        if let Some(t) = self.terrain {
            t.apply(f)?;
        }
        if let Some(m) = self.models {
            m.apply(&mut f.models)?;
        }
        if let Some(l) = self.lights {
            l.apply(&mut f.lights)?;
        }
        self.door_colors
            .apply(&mut f.doors, |door| &mut door.color)?;
        self.door_style
            .apply(&mut f.doors, |door| &mut door.style)?;
        self.door_painted
            .apply(&mut f.doors, |door| &mut door.painted)?;
        self.plants.apply(&mut f.scenery)?;
        for (id, removed) in self.visibility {
            f.scene_objects
                .get_mut(&id)
                .ok_or_else(|| io::Error::other("Missing named object"))?
                .removed = removed;
        }
        self.solids.apply(&mut f.solids)?;
        self.details.apply(&mut f.decorations)?;
        self.marks.apply(&mut f.decals)?;
        if let Some(variations) = self.variations {
            variations.apply(&mut f.texture_variations)?;
        }
        if let Some(edits) = self.mesh_edits {
            edits.apply(&mut f.design.mesh_edits)?;
        }
        update(&mut f.design.objects, self.objects);
        if let Some(removed) = self.removed {
            f.design.removed = removed;
        }
        update(&mut f.design.finishes, self.finishes);
        update(&mut f.surface_tiles, self.tiles);
        Ok(())
    }
}

// A checkpoint can restore the editable fields, never replace the package,
// spawn list, scene path or other server configuration.
pub fn restore(now: &MapFile, old: &MapFile) -> Result<Operation, String> {
    if now.id != old.id || now.visual_scene != old.visual_scene {
        return Err("Wrong map for checkpoint".into());
    }
    let delta = Delta::between(now, old);
    let mut copy: MapFile =
        serde_json::from_slice(&serde_json::to_vec(now).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    delta.clone().apply(&mut copy).map_err(|e| e.to_string())?;
    if &copy != old {
        return Err("Checkpoint includes changes outside the editable layers".into());
    }
    Ok(Operation::Restore {
        delta: Box::new(delta),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn mesh_override_replaces_and_clears_one_primitive_over_the_wire() {
        let before = crate::sim::maps::fixture(Level::Range);
        let mut file = crate::sim::maps::fixture(Level::Range);
        let mut peer = crate::sim::maps::fixture(Level::Range);
        let target = json!({"kind":"detail","index":0,"primitive":0});
        let operation = |edit| {
            serde_json::from_slice::<Operation>(
                &serde_json::to_vec(&json!({"kind":"mesh","edit":edit})).unwrap(),
            )
        };
        for edit in [
            json!({"target":target,"positions":{"2":[0.25,0.5,0.75]},"texture":"soil"}),
            json!({"target":target,"roughness":0.5}),
            json!({"target":target,"uvs":{"1":[0.25,0.5]}}),
            json!({"target":target}),
        ] {
            operation(edit.clone()).unwrap().edit(&mut file).unwrap();
            file.validate(Level::Range).unwrap();
            let delta = serde_json::to_vec(&Delta::between(&peer, &file)).unwrap();
            serde_json::from_slice::<Delta>(&delta)
                .unwrap()
                .apply(&mut peer)
                .unwrap();
            assert!(peer == file);
            assert_eq!(
                file.design.mesh_edits.is_empty(),
                edit == json!({"target":target})
            );
            if let Some(actual) = file.design.mesh_edits.first() {
                assert_eq!(serde_json::to_value(actual).unwrap(), edit);
            }
        }
        assert!(file == before);
        assert!(operation(json!({"target":target,"positions":{"1000000":[0,0,0]}})).is_err());
        assert!(
            operation(json!({"target":{"kind":"scene","index":1,"primitive":0},"color":1}))
                .unwrap()
                .edit(&mut file)
                .is_err()
        );
        operation(json!({"target":target,"jpeg":"invalid"}))
            .unwrap()
            .edit(&mut file)
            .unwrap();
        assert!(file.validate(Level::Range).is_err());
    }

    #[test]
    fn area_design_undo_restores_marks_and_prop_group_together() {
        let before = crate::sim::maps::fixture(Level::Range);
        let mut file = crate::sim::maps::fixture(Level::Range);
        let i = file.solids.iter().position(movable).unwrap();
        let op: Operation = serde_json::from_value(json!({
            "kind":"dress","id":"letters",
            "decorations":[{"shape":"box","pos":[1,1,1],"size":[0.15,0.004,0.2],
                "rot":[0,0,0,1],"material":{"color":123,"roughness":0.8,"metallic":0}}],
            "decals":[{"target":{"solid":i},"face":"front","pattern":"grime",
                "offset":[0,0],"size":[1,1],"color":123,"opacity":0.5}]
        }))
        .unwrap();
        op.edit(&mut file).unwrap();
        file.validate(Level::Range).unwrap();
        assert_eq!(file.solids, before.solids);
        assert_eq!(file.decals.len(), before.decals.len() + 1);
        assert!(
            file.design.objects["letters"]
                .decorations
                .contains(&before.decorations.len())
        );
        Delta::between(&file, &before).apply(&mut file).unwrap();
        assert_eq!(
            serde_json::to_value(file).unwrap(),
            serde_json::to_value(before).unwrap()
        );
    }

    #[test]
    fn mixed_transform_uses_one_pivot_and_preserves_groups() {
        let mut f = crate::sim::maps::fixture(Level::Range);
        let i = f.solids.iter().position(movable).unwrap();
        let j = f.decorations.len();
        let detail = serde_json::from_value(json!({"shape":"box","pos":[1,1,1],"size":[1,1,1],
                "rot":[0,0,0,1],"material":{"color":123,"roughness":0.8,"metallic":0}}))
        .unwrap();
        f.decorations.push(detail);
        let transform = |ids: Vec<String>| {
            serde_json::from_value::<Operation>(json!({
                "kind":"transform","ids":ids,"translation":[1,0,0],"yaw_deg":180,"scale":1
            }))
            .unwrap()
        };
        let solid = format!("solid-{i}");
        let detail = format!("detail-{j}");
        let before: MapFile = serde_json::from_slice(&serde_json::to_vec(&f).unwrap()).unwrap();
        assert!(
            transform(vec![solid.clone(), solid.clone()])
                .edit(&mut f)
                .is_err()
        );
        assert!(
            transform(vec![solid.clone(), "detail-999999".into()])
                .edit(&mut f)
                .is_err()
        );
        assert_eq!(f, before);
        transform(vec![solid, detail]).edit(&mut f).unwrap();
        assert!((f.solids[i].pos[0] - 2.).abs() < 1e-4);
        assert!((f.decorations[j].pos[0] - before.solids[i].pos[0] - 1.).abs() < 1e-4);
        assert_eq!(f.design, before.design);
        Delta::between(&f, &before).apply(&mut f).unwrap();
        assert_eq!(f, before);
    }

    #[test]
    fn copied_marks_follow_their_assembly_and_checkpoint_restore_reverses_the_copy() {
        let mut file = crate::sim::maps::fixture(Level::Range);
        let id = file.solids.iter().position(movable).unwrap();
        let apply = |file: &mut MapFile, value| {
            let op: Operation = serde_json::from_value(value).unwrap();
            op.edit(file).unwrap();
            file.validate(Level::Range).unwrap();
        };
        apply(
            &mut file,
            json!({"kind":"group","id":"gate","members":{"solids":[id]}}),
        );
        apply(
            &mut file,
            json!({"kind":"decal","value":{"target":{"solid":id},"face":"front","pattern":"grime","offset":[0,0],"size":[1,1],"color":123,"opacity":0.5}}),
        );
        let original: MapFile =
            serde_json::from_slice(&serde_json::to_vec(&file).unwrap()).unwrap();
        let second = file.solids.len();
        apply(
            &mut file,
            json!({"kind":"transform","id":"gate","duplicate_as":"copy","translation":[1,0,0],"yaw_deg":30,"scale":0.5}),
        );
        assert_eq!(
            file.decals.last().unwrap().target,
            DecalTarget::Solid(second)
        );
        assert_eq!(file.decals.last().unwrap().size, [0.5, 0.5]);
        apply(&mut file, json!({"kind":"delete","id":"gate"}));
        assert!(file.to_range(Level::Range).unwrap().0[id].disabled);
        assert_eq!(file.decals.len(), 1);
        let op = restore(&file, &original).unwrap();
        let wire = serde_json::to_vec(&op).unwrap();
        serde_json::from_slice::<Operation>(&wire)
            .unwrap()
            .edit(&mut file)
            .unwrap();
        assert_eq!(file, original);
    }
}
