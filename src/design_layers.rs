//! Named design alternatives over one shared base.
//!
//! The top-level map always holds the layer being shown, so play, collision
//! and every edit path read it unchanged. Inactive alternatives are stored as
//! sparse changes over the shared base. Slots an alternative appended are
//! placed after every slot the base has when it is shown again, and every
//! reference into them follows, so later shared additions never collide with
//! them. While an alternative is shown, the base is kept as the same kind of
//! sparse change from the shown map. Everything is typed so that a server
//! and its clients rebuild byte-identical maps.
use super::{
    DecalData, DecalTarget, Decoration, MapFile, MapLight, MapModel, SceneryData, SolidData,
    TerrainMesh, TextureVariation,
    design_data::{Assembly, Finish, MeshEdit},
    invalid,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io};

/// The shared layer every alternative builds on.
pub const BASE: &str = "base";
pub const MAX_ALTERNATIVES: usize = 8;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layers {
    /// The alternative the top-level map shows. Absent while the base is shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active: Option<String>,
    /// While an alternative is shown: how to recover the base from the top-level map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base: Option<Layer>,
    /// Alternatives not being shown, as changes over the base.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    alternatives: BTreeMap<String, Layer>,
}

/// Slot changes to one list: replaced slots, a shorter length or appended slots.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Fork<T> {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    put: Vec<(usize, T)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cut: Option<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    added: Vec<T>,
}

impl<T> Default for Fork<T> {
    fn default() -> Self {
        Self {
            put: Vec::new(),
            cut: None,
            added: Vec::new(),
        }
    }
}

impl<T: Clone + PartialEq> Fork<T> {
    fn between(a: &[T], b: &[T]) -> Self {
        let common = a.len().min(b.len());
        Self {
            put: (0..common)
                .filter(|&i| a[i] != b[i])
                .map(|i| (i, b[i].clone()))
                .collect(),
            cut: (b.len() < a.len()).then_some(b.len()),
            added: b[common..].to_vec(),
        }
    }

    fn unchanged(&self) -> bool {
        self.put.is_empty() && self.cut.is_none() && self.added.is_empty()
    }

    /// Slots replaced past the end of a shorter base are gone and skipped.
    fn apply(&self, to: &mut Vec<T>, follow: impl Fn(&T) -> T) {
        for (i, v) in &self.put {
            if let Some(slot) = to.get_mut(*i) {
                *slot = follow(v);
            }
        }
        if let Some(n) = self.cut {
            to.truncate(n);
        }
        to.extend(self.added.iter().map(follow));
    }
}

/// Terrain samples changed in place, or the whole terrain when its grid changed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Terrain {
    Samples {
        heights: Vec<(usize, f32)>,
        wear_enabled: Option<bool>,
        wear: Vec<(usize, u8)>,
    },
    Replace(Option<TerrainMesh>),
}

impl Terrain {
    fn between(a: &Option<TerrainMesh>, b: &Option<TerrainMesh>) -> Option<Self> {
        if a == b {
            return None;
        }
        let (Some(x), Some(y)) = (a, b) else {
            return Some(Self::Replace(b.clone()));
        };
        let grid = |t: &TerrainMesh| TerrainMesh {
            heights: vec![],
            wear: vec![],
            ..t.clone()
        };
        if x.heights.len() != y.heights.len() || grid(x) != grid(y) {
            return Some(Self::Replace(b.clone()));
        }
        Some(Self::Samples {
            heights: (0..y.heights.len())
                .filter(|&i| x.heights[i] != y.heights[i])
                .map(|i| (i, y.heights[i]))
                .collect(),
            wear_enabled: (x.wear.is_empty() != y.wear.is_empty()).then_some(!y.wear.is_empty()),
            wear: (0..y.wear.len())
                .filter(|&i| x.wear.get(i).copied().unwrap_or_default() != y.wear[i])
                .map(|i| (i, y.wear[i]))
                .collect(),
        })
    }

    fn apply(&self, to: &mut Option<TerrainMesh>) {
        match self {
            Self::Replace(t) => to.clone_from(t),
            Self::Samples {
                heights,
                wear_enabled,
                wear,
            } => {
                let Some(t) = to else { return };
                for &(i, h) in heights {
                    if let Some(slot) = t.heights.get_mut(i) {
                        *slot = h;
                    }
                }
                // Height-only overrides inherit wear added on the shared base.
                // Never allocate from a length supplied by the layer file.
                if *wear_enabled == Some(false) {
                    t.wear.clear();
                } else if *wear_enabled == Some(true) || !wear.is_empty() {
                    t.wear.resize(t.heights.len(), 0);
                }
                for &(i, w) in wear {
                    if let Some(slot) = t.wear.get_mut(i) {
                        *slot = w;
                    }
                }
            }
        }
    }
}

/// List lengths of the map a layer was captured against. Indices at or past
/// them name the layer's own appended slots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Anchor {
    solids: usize,
    decorations: usize,
    models: usize,
}

/// Changes to one field of a fixed list. An alternative inherits every
/// other field from the current base, even after the base changes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FieldChanges<T>(Vec<(usize, T)>);

impl<T: Copy + PartialEq> FieldChanges<T> {
    pub fn between<R>(a: &[R], b: &[R], field: impl Fn(&R) -> T) -> Self {
        Self(
            a.iter()
                .zip(b)
                .enumerate()
                .filter_map(|(i, (old, new))| {
                    let value = field(new);
                    (field(old) != value).then_some((i, value))
                })
                .collect(),
        )
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn apply<R>(&self, rows: &mut [R], field: impl Fn(&mut R) -> &mut T) -> io::Result<()> {
        for &(i, value) in &self.0 {
            let row = rows
                .get_mut(i)
                .ok_or_else(|| invalid("Missing edit slot"))?;
            *field(row) = value;
        }
        Ok(())
    }
}

/// Every field a live edit may change, as changes from one map to another.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Layer {
    anchor: Anchor,
    #[serde(skip_serializing_if = "Fork::unchanged")]
    solids: Fork<SolidData>,
    #[serde(skip_serializing_if = "Fork::unchanged")]
    decorations: Fork<Decoration>,
    #[serde(skip_serializing_if = "Fork::unchanged")]
    scenery: Fork<SceneryData>,
    #[serde(skip_serializing_if = "Fork::unchanged")]
    decals: Fork<DecalData>,
    #[serde(skip_serializing_if = "Fork::unchanged")]
    models: Fork<MapModel>,
    #[serde(skip_serializing_if = "Fork::unchanged")]
    lights: Fork<MapLight>,
    #[serde(default, skip_serializing_if = "FieldChanges::is_empty")]
    door_colors: FieldChanges<u32>,
    #[serde(default, skip_serializing_if = "FieldChanges::is_empty")]
    door_style: FieldChanges<Option<crate::sim::maps::DoorStyle>>,
    #[serde(default, skip_serializing_if = "FieldChanges::is_empty")]
    door_painted: FieldChanges<bool>,
    #[serde(skip_serializing_if = "Fork::unchanged")]
    variations: Fork<TextureVariation>,
    #[serde(skip_serializing_if = "Fork::unchanged")]
    mesh_edits: Fork<MeshEdit>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    tiles: BTreeMap<usize, Option<String>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    objects: BTreeMap<String, Option<Assembly>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    finishes: BTreeMap<String, Option<Finish>>,
    /// Removed here but not in the map it was captured against.
    #[serde(skip_serializing_if = "empty")]
    hidden: Assembly,
    /// Removed in the map it was captured against but not here.
    #[serde(skip_serializing_if = "empty")]
    shown: Assembly,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    visibility: BTreeMap<String, bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    terrain: Option<Terrain>,
}

fn empty(a: &Assembly) -> bool {
    a.solids.is_empty() && a.decorations.is_empty()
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

fn minus(a: &Assembly, b: &Assembly) -> Assembly {
    Assembly {
        solids: a.solids.difference(&b.solids).copied().collect(),
        decorations: a.decorations.difference(&b.decorations).copied().collect(),
    }
}

/// Moves the layer's own slots to just past the slots of the map it is applied to.
#[derive(Clone, Copy)]
struct Rebase {
    solids: (usize, usize),
    decorations: (usize, usize),
    models: (usize, usize),
}

impl Rebase {
    fn shift((anchor, now): (usize, usize), i: usize) -> usize {
        if i >= anchor {
            (i - anchor).saturating_add(now)
        } else {
            i
        }
    }
    fn solid(self, i: usize) -> usize {
        Self::shift(self.solids, i)
    }
    fn decoration(self, i: usize) -> usize {
        Self::shift(self.decorations, i)
    }
    fn model(self, i: usize) -> usize {
        Self::shift(self.models, i)
    }
    fn assembly(self, a: &Assembly) -> Assembly {
        Assembly {
            solids: a.solids.iter().map(|&i| self.solid(i)).collect(),
            decorations: a.decorations.iter().map(|&i| self.decoration(i)).collect(),
        }
    }
    fn decal(self, d: &DecalData) -> DecalData {
        let mut d = d.clone();
        d.target = match d.target {
            DecalTarget::Solid(i) => DecalTarget::Solid(self.solid(i)),
            DecalTarget::Decoration(i) => DecalTarget::Decoration(self.decoration(i)),
            DecalTarget::Mesh {
                model,
                primitive,
                point,
                normal,
            } => DecalTarget::Mesh {
                model: model.map(|i| self.model(i)),
                primitive,
                point,
                normal,
            },
        };
        d
    }
    fn mesh_edit(self, e: &MeshEdit) -> MeshEdit {
        let mut e = e.clone();
        e.target.index = match e.target.kind.as_str() {
            "detail" => self.decoration(e.target.index),
            "model" => self.model(e.target.index),
            _ => e.target.index,
        };
        e
    }
}

impl Layer {
    /// The changes that turn `a` into `b`. Fails when `b` differs from `a`
    /// outside the fields a layer can hold. Both must have no layers.
    fn capture(a: &MapFile, b: &MapFile) -> io::Result<Self> {
        let layer = Self {
            anchor: Anchor {
                solids: a.solids.len(),
                decorations: a.decorations.len(),
                models: a.models.len(),
            },
            solids: Fork::between(&a.solids, &b.solids),
            decorations: Fork::between(&a.decorations, &b.decorations),
            scenery: Fork::between(&a.scenery, &b.scenery),
            decals: Fork::between(&a.decals, &b.decals),
            models: Fork::between(&a.models, &b.models),
            lights: Fork::between(&a.lights, &b.lights),
            door_colors: FieldChanges::between(&a.doors, &b.doors, |door| door.color),
            door_style: FieldChanges::between(&a.doors, &b.doors, |door| door.style),
            door_painted: FieldChanges::between(&a.doors, &b.doors, |door| door.painted),
            variations: Fork::between(&a.texture_variations, &b.texture_variations),
            mesh_edits: Fork::between(&a.design.mesh_edits, &b.design.mesh_edits),
            tiles: diff(&a.surface_tiles, &b.surface_tiles),
            objects: diff(&a.design.objects, &b.design.objects),
            finishes: diff(&a.design.finishes, &b.design.finishes),
            hidden: minus(&b.design.removed, &a.design.removed),
            shown: minus(&a.design.removed, &b.design.removed),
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
            terrain: Terrain::between(&a.terrain, &b.terrain),
        };
        let mut probe = a.clone();
        layer.apply_to(&mut probe)?;
        if probe != *b {
            return Err(invalid(
                "This change touches map data a design layer cannot hold",
            ));
        }
        Ok(layer)
    }

    /// Apply to `f`, which may have gained or lost slots since the capture.
    fn apply_to(&self, f: &mut MapFile) -> io::Result<()> {
        let r = Rebase {
            solids: (self.anchor.solids, f.solids.len()),
            decorations: (self.anchor.decorations, f.decorations.len()),
            models: (self.anchor.models, f.models.len()),
        };
        self.solids.apply(&mut f.solids, Clone::clone);
        self.decorations.apply(&mut f.decorations, Clone::clone);
        self.scenery.apply(&mut f.scenery, Clone::clone);
        self.models.apply(&mut f.models, Clone::clone);
        self.lights.apply(&mut f.lights, Clone::clone);
        self.door_colors
            .apply(&mut f.doors, |door| &mut door.color)?;
        self.door_style
            .apply(&mut f.doors, |door| &mut door.style)?;
        self.door_painted
            .apply(&mut f.doors, |door| &mut door.painted)?;
        self.variations
            .apply(&mut f.texture_variations, Clone::clone);
        self.decals.apply(&mut f.decals, |d| r.decal(d));
        self.mesh_edits
            .apply(&mut f.design.mesh_edits, |e| r.mesh_edit(e));
        for (&i, tile) in &self.tiles {
            let i = r.solid(i);
            match tile {
                Some(t) => f.surface_tiles.insert(i, t.clone()),
                None => f.surface_tiles.remove(&i),
            };
        }
        for (id, members) in &self.objects {
            match members {
                Some(m) => f.design.objects.insert(id.clone(), r.assembly(m)),
                None => f.design.objects.remove(id),
            };
        }
        for (id, finish) in &self.finishes {
            match finish {
                Some(v) => f.design.finishes.insert(id.clone(), v.clone()),
                None => f.design.finishes.remove(id),
            };
        }
        let removed = &mut f.design.removed;
        removed.solids.retain(|i| !self.shown.solids.contains(i));
        removed
            .decorations
            .retain(|i| !self.shown.decorations.contains(i));
        let hidden = r.assembly(&self.hidden);
        removed.solids.extend(hidden.solids);
        removed.decorations.extend(hidden.decorations);
        for (id, gone) in &self.visibility {
            if let Some(o) = f.scene_objects.get_mut(id) {
                o.removed = *gone;
            }
        }
        if let Some(t) = &self.terrain {
            t.apply(&mut f.terrain);
        }
        Ok(())
    }
}

/// A layer name a designer can type: letters, digits, spaces and simple
/// punctuation, without surrounding spaces. "base" is reserved.
pub fn valid_name(name: &str) -> bool {
    (1..=48).contains(&name.len())
        && name.trim() == name
        && !name.eq_ignore_ascii_case(BASE)
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-' | '.' | '\'' | '(' | ')'))
}

impl Layers {
    pub fn validate(&self) -> io::Result<()> {
        let count = self.alternatives.len() + usize::from(self.active.is_some());
        if self.active.is_some() != self.base.is_some()
            || count > MAX_ALTERNATIVES
            || self
                .active
                .iter()
                .chain(self.alternatives.keys())
                .any(|n| !valid_name(n))
            || self
                .active
                .as_ref()
                .is_some_and(|n| self.alternatives.contains_key(n))
        {
            return Err(invalid("Invalid design layers"));
        }
        Ok(())
    }
}

/// "base" first, then every alternative in name order.
pub fn names(file: &MapFile) -> Vec<String> {
    let mut names = vec![BASE.to_owned()];
    if let Some(l) = &file.layers {
        let mut rest: Vec<&String> = l.alternatives.keys().chain(&l.active).collect();
        rest.sort();
        names.extend(rest.into_iter().cloned());
    }
    names
}

/// The layer the top-level map shows.
pub fn active(file: &MapFile) -> &str {
    file.layers
        .as_ref()
        .and_then(|l| l.active.as_deref())
        .unwrap_or(BASE)
}

/// The shared base while an alternative is shown, without layers.
pub fn base(file: &MapFile) -> io::Result<Option<MapFile>> {
    let Some(inverse) = file.layers.as_ref().and_then(|l| l.base.as_ref()) else {
        return Ok(None);
    };
    let mut base = file.clone();
    base.layers = None;
    inverse.apply_to(&mut base)?;
    Ok(Some(base))
}

/// After an edit to the shown alternative, record the unchanged `base` (from
/// [`base`] before the edit) against the edited map. Fails when the edit
/// cannot be held in a layer.
pub fn rebind(file: &mut MapFile, base: &MapFile) -> io::Result<()> {
    let layers = file.layers.take();
    let inverse = Layer::capture(file, base);
    file.layers = layers;
    let inverse = inverse?;
    file.layers
        .as_mut()
        .filter(|l| l.active.is_some())
        .ok_or_else(|| invalid("No alternative is shown"))?
        .base = Some(inverse);
    Ok(())
}

/// Split the map into its base and its layers, the shown one stored with the others.
fn shelve(file: &mut MapFile) -> io::Result<(MapFile, Layers)> {
    let mut layers = file.layers.take().map(|l| *l).unwrap_or_default();
    let base = match layers.active.take() {
        None => file.clone(),
        Some(name) => {
            let inverse = layers.base.take().ok_or_else(|| invalid("Missing base"))?;
            let mut base = file.clone();
            inverse.apply_to(&mut base)?;
            layers
                .alternatives
                .insert(name, Layer::capture(&base, file)?);
            base
        }
    };
    Ok((base, layers))
}

/// Show `name` from the split map.
fn show(file: &mut MapFile, base: MapFile, mut layers: Layers, name: &str) -> io::Result<()> {
    if name == BASE {
        *file = base;
    } else {
        let layer = layers
            .alternatives
            .remove(name)
            .ok_or_else(|| invalid(format!("No design layer named {name}")))?;
        let mut view = base.clone();
        layer.apply_to(&mut view)?;
        layers.base = Some(Layer::capture(&view, &base)?);
        layers.active = Some(name.to_owned());
        *file = view;
    }
    file.layers = (layers != Layers::default()).then(|| Box::new(layers));
    Ok(())
}

/// Show another layer. On error `file` is unspecified: work on a copy.
pub fn switch(file: &mut MapFile, name: &str) -> io::Result<()> {
    if active(file) == name {
        return Err(invalid(format!("Already showing {name}")));
    }
    if !names(file).iter().any(|n| n == name) {
        return Err(invalid(format!("No design layer named {name}")));
    }
    let (base, layers) = shelve(file)?;
    show(file, base, layers, name)
}

/// Add an alternative and show it: a copy of the shown layer, or of the base.
/// On error `file` is unspecified: work on a copy.
pub fn create(file: &mut MapFile, name: &str, copy: bool) -> io::Result<()> {
    let names = names(file);
    if !valid_name(name) {
        return Err(invalid(
            "Name a layer with up to 48 letters, digits, spaces or _-.'()",
        ));
    }
    if names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
        return Err(invalid(format!("A design layer named {name} exists")));
    }
    if names.len() > MAX_ALTERNATIVES {
        return Err(invalid(format!(
            "At most {MAX_ALTERNATIVES} alternatives per map"
        )));
    }
    let from = active(file).to_owned();
    let (base, mut layers) = shelve(file)?;
    let layer = match layers.alternatives.get(&from) {
        Some(shown) if copy => shown.clone(),
        _ => Layer::capture(&base, &base)?,
    };
    layers.alternatives.insert(name.to_owned(), layer);
    show(file, base, layers, name)
}

/// Make the shown alternative the base. Other alternatives keep their own
/// changes over it. On error `file` is unspecified: work on a copy.
pub fn promote(file: &mut MapFile) -> io::Result<()> {
    let Some(original) = base(file)? else {
        return Err(invalid("Show an alternative to promote"));
    };
    let mut layers = file
        .layers
        .take()
        .ok_or_else(|| invalid("Missing layers"))?;
    // An untouched duplicate already matches the new base. Keeping its
    // additions would draw a second copy at exactly the same coordinates.
    for layer in layers.alternatives.values_mut() {
        let mut other = original.clone();
        layer.apply_to(&mut other)?;
        if other == *file {
            *layer = Layer::default();
        }
    }
    layers.active = None;
    layers.base = None;
    if !layers.alternatives.is_empty() {
        file.layers = Some(layers);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Level;

    fn wall(x: f32) -> SolidData {
        SolidData {
            name: "wall".into(),
            pos: [x, 1., -6.],
            rot: [0., 0., 0., 1.],
            size: [1., 2., 0.2],
            color: 0x808080,
            collision_only: false,
            material: None,
        }
    }

    fn plant(x: f32) -> SceneryData {
        SceneryData {
            name: "grass".into(),
            pos: [x, 0., -4.],
            rot: [0., 0., 0., 1.],
            scale: [1.; 3],
        }
    }

    fn reload(file: &MapFile) -> MapFile {
        let bytes = serde_json::to_vec(file).unwrap();
        let back: MapFile = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(serde_json::to_vec(&back).unwrap(), bytes);
        back
    }

    #[test]
    fn a_local_paint_choice_inherits_later_base_color_changes() {
        let mut file = crate::sim::maps::fixture(Level::Range);
        let original = file.doors[0];
        create(&mut file, "Paint", false).unwrap();
        let shared = base(&file).unwrap().unwrap();
        file.doors[0].painted = !original.painted;
        rebind(&mut file, &shared).unwrap();
        switch(&mut file, BASE).unwrap();
        file.doors[0].color ^= 0xffffff;
        let updated = file.doors[0];
        let mut file = reload(&file);
        switch(&mut file, "Paint").unwrap();
        assert_eq!(file.doors[0].color, updated.color);
        assert_ne!(file.doors[0].painted, original.painted);
        switch(&mut file, BASE).unwrap();
        assert_eq!(file.doors[0], updated);
    }

    #[test]
    fn a_map_without_alternatives_keeps_its_old_bytes() {
        let file = crate::sim::maps::fixture(Level::Range);
        let before = serde_json::to_vec(&file).unwrap();
        assert!(!String::from_utf8_lossy(&before).contains("layers"));
        let mut copy = reload(&file);
        create(&mut copy, "Lawn", false).unwrap();
        switch(&mut copy, BASE).unwrap();
        assert_ne!(serde_json::to_vec(&copy).unwrap(), before);
        promote(&mut copy).unwrap_err();
        switch(&mut copy, "Lawn").unwrap();
        promote(&mut copy).unwrap();
        assert_eq!(serde_json::to_vec(&copy).unwrap(), before);
    }

    #[test]
    fn local_slots_follow_shared_additions_made_after_them() {
        let mut file = crate::sim::maps::fixture(Level::Range);
        let n = file.solids.len();
        let d = file.decorations.len();
        create(&mut file, "A", false).unwrap();
        // Edits take the base first and record it against the edited map after.
        let base_now = base(&file).unwrap().unwrap();
        file.solids.push(wall(1.));
        let local = n;
        file.surface_tiles.insert(local, "tile-a".into());
        file.design.objects.insert(
            "shed".into(),
            Assembly {
                solids: [local].into(),
                decorations: Default::default(),
            },
        );
        rebind(&mut file, &base_now).unwrap();
        switch(&mut file, BASE).unwrap();
        assert_eq!(file.solids.len(), n);
        assert!(file.surface_tiles.is_empty() && file.design.objects.is_empty());
        // Two shared walls land on the slots the alternative used.
        file.solids.extend([wall(5.), wall(6.)]);
        file.validate(Level::Range).unwrap();
        let mut file = reload(&file);
        switch(&mut file, "A").unwrap();
        file.design.validate(&file).unwrap();
        assert_eq!(file.solids.len(), n + 3);
        assert_eq!(file.solids[n..], [wall(5.), wall(6.), wall(1.)]);
        assert_eq!(file.surface_tiles.keys().collect::<Vec<_>>(), [&(n + 2)]);
        assert_eq!(
            file.design.objects["shed"].solids,
            [n + 2].into_iter().collect()
        );
        assert_eq!(file.decorations.len(), d);
        // Back on the base the alternative's slots are gone again.
        switch(&mut file, BASE).unwrap();
        assert_eq!(file.solids[n..], [wall(5.), wall(6.)]);
    }

    #[test]
    fn copies_and_promotion_carry_the_shown_alternative() {
        let mut file = crate::sim::maps::fixture(Level::Range);
        let plants = file.scenery.len();
        create(&mut file, "Wild", false).unwrap();
        let b = base(&file).unwrap().unwrap();
        file.scenery.push(plant(1.));
        rebind(&mut file, &b).unwrap();
        create(&mut file, "Wild 2", true).unwrap();
        assert_eq!(file.scenery.len(), plants + 1);
        create(&mut file, "wild", true).unwrap_err();
        create(&mut file, "base", false).unwrap_err();
        assert_eq!(names(&file), ["base", "Wild", "Wild 2"]);
        promote(&mut file).unwrap();
        assert_eq!(active(&file), BASE);
        assert_eq!(file.scenery.len(), plants + 1);
        switch(&mut file, "Wild").unwrap();
        // The untouched original now inherits the promoted plant exactly once.
        assert_eq!(file.scenery.len(), plants + 1);
    }
}
