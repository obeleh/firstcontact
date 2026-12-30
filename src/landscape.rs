//! Sparse terrain and scenery changes. Slots are addressed against the pinned map.
use super::*;
use crate::sim::maps::{DecalTarget, MapLight, MapModel, SceneryData, design_data::Assembly};
use std::collections::BTreeSet;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    index: usize,
    height: Option<f32>,
    wear: Option<u8>,
}

#[derive(Default, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Landscape {
    samples: Vec<Sample>,
    remove_models: BTreeSet<usize>,
    remove_plants: BTreeSet<usize>,
    remove_lights: BTreeSet<usize>,
    remove_details: BTreeSet<usize>,
    models: Vec<MapModel>,
    plants: Vec<SceneryData>,
    lights: Vec<MapLight>,
}
impl Landscape {
    pub fn edit(self, f: &mut MapFile) -> Result<(), String> {
        if self.samples.len() > 768 {
            return Err("Use at most 768 terrain samples per edit".into());
        }
        let mut seen = BTreeSet::new();
        for sample in self.samples {
            let t = f.terrain.as_mut().ok_or("Map has no terrain")?;
            if !seen.insert(sample.index) || (sample.height.is_none() && sample.wear.is_none()) {
                return Err("Use one change per terrain sample".into());
            }
            let h = t
                .heights
                .get_mut(sample.index)
                .ok_or("Invalid terrain sample")?;
            if let Some(y) = sample.height {
                *h = y;
            }
            if let Some(wear) = sample.wear {
                if t.wear.is_empty() {
                    t.wear.resize(t.heights.len(), 0);
                }
                t.wear[sample.index] = wear;
            }
        }
        for &i in &self.remove_details {
            if i >= f.decorations.len()
                || f.design.removed.decorations.contains(&i)
                || f.design
                    .objects
                    .values()
                    .any(|g| g.decorations.contains(&i))
            {
                return Err("Select ungrouped visible details".into());
            }
        }
        assembly::remove_members(
            f,
            Assembly {
                decorations: self.remove_details,
                ..Default::default()
            },
        );
        // Swap from the tail so a single removal does not transmit the rest
        // of a forest. Keep the moved instance's decals and mesh overrides.
        for i in self.remove_models.into_iter().rev() {
            if i >= f.models.len() {
                return Err("Invalid model".into());
            }
            f.models.swap_remove(i);
            let last = f.models.len();
            let remap = |index: &mut usize| {
                if *index == i {
                    return false;
                }
                if *index == last {
                    *index = i;
                }
                true
            };
            f.design
                .mesh_edits
                .retain_mut(|e| e.target.kind != "model" || remap(&mut e.target.index));
            f.decals.retain_mut(|d| match &mut d.target {
                DecalTarget::Mesh {
                    model: Some(index), ..
                } => remap(index),
                _ => true,
            });
        }
        for i in self.remove_plants.into_iter().rev() {
            if i >= f.scenery.len() {
                return Err("Invalid plant".into());
            }
            f.scenery.swap_remove(i);
        }
        for i in self.remove_lights.into_iter().rev() {
            if i >= f.lights.len() {
                return Err("Invalid light".into());
            }
            f.lights.swap_remove(i);
        }
        f.models.extend(self.models);
        f.scenery.extend(self.plants);
        f.lights.extend(self.lights);
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TerrainDelta {
    wear: bool,
    put: Vec<(usize, f32, u8)>,
}
impl TerrainDelta {
    pub fn between(a: &MapFile, b: &MapFile) -> Option<Self> {
        let (a, b) = (a.terrain.as_ref()?, b.terrain.as_ref()?);
        if a.heights == b.heights && a.wear == b.wear {
            return None;
        }
        let put = b
            .heights
            .iter()
            .enumerate()
            .filter(|(i, h)| {
                a.heights.get(*i) != Some(*h)
                    || a.wear.get(*i).copied().unwrap_or_default()
                        != b.wear.get(*i).copied().unwrap_or_default()
            })
            .map(|(i, h)| (i, *h, b.wear.get(i).copied().unwrap_or_default()))
            .collect();
        Some(Self {
            wear: !b.wear.is_empty(),
            put,
        })
    }
    pub fn apply(self, f: &mut MapFile) -> io::Result<()> {
        let t = f
            .terrain
            .as_mut()
            .ok_or_else(|| io::Error::other("Missing terrain"))?;
        if self.wear {
            t.wear.resize(t.heights.len(), 0)
        } else {
            t.wear.clear()
        }
        for (i, h, w) in self.put {
            *t.heights
                .get_mut(i)
                .ok_or_else(|| io::Error::other("Invalid terrain sample"))? = h;
            if self.wear {
                t.wear[i] = w
            }
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "client"))]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn landscape_preview_matches_peer_and_undo() {
        let original = include_bytes!("../assets/maps/temple.map.json");
        let read = || serde_json::from_slice::<MapFile>(original).unwrap();
        let mut peer = read();
        let session = EditorSession::from_map_file(Level::Castle, PathBuf::new(), read()).unwrap();
        let mut world = peer.to_range(Level::Castle).unwrap();
        let mut bytes = std::sync::Arc::<[u8]>::from(original.as_slice());
        let player = Player::default();
        let eye = player.feet + Vec3::Y;
        let mut live = Live::default();
        live.toggle(true, 1, "/edit on").unwrap();
        let mut revision = [0; 32];
        let index = peer.terrain.as_ref().unwrap().cols * 151 + 145;
        let point = vec3(28., 1., 36.4);
        assert_eq!(world.ray(point, Vec3::NEG_Y, 3.).unwrap().name, "ground");
        let op = json!({"operation":{"kind":"landscape","changes":{"samples":[{"index":index,"height":-0.8,"wear":217}],"remove_models":[0],"remove_plants":[0],"remove_lights":[0]}}});
        let patch = serde_json::from_value(op.clone()).unwrap();
        let preview = preview(
            &session,
            &world,
            &player,
            eye,
            Vec3::NEG_Z,
            usize::MAX,
            &patch,
        )
        .unwrap();
        for (i, p) in [op, json!({"step":-1})].into_iter().enumerate() {
            live.last.clear();
            let req = Request {
                eye,
                base: revision,
                forward: Vec3::NEG_Z,
                surface: usize::MAX,
                patch: Some(p.to_string()),
            };
            let (data, _) = live
                .apply(
                    1,
                    req,
                    &mut world,
                    &mut revision,
                    &mut bytes,
                    &player,
                    std::iter::empty(),
                )
                .unwrap();
            let other = receive(&mut peer, Level::Castle, revision, &data).unwrap();
            let expected = if i == 0 { "water" } else { "ground" };
            for map in [&world, &other] {
                assert_eq!(map.ray(point, Vec3::NEG_Y, 3.).unwrap().name, expected);
            }
            if i == 0 {
                assert_eq!(preview.4, Some(revision));
                assert!(world.5.live_edit.is_none());
                assert_eq!(peer.terrain.as_ref().unwrap().wear[index], 217);
                assert_eq!(peer.models[0], *session.file.models.last().unwrap());
            }
        }
        assert!(peer == session.file);
    }
}
