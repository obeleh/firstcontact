//! Recover the two wall assemblies emitted by make-temple-map.py, including
//! older packages without object IDs. Never expose a general collision editor.
use super::*;
use crate::sim::maps::design_data::{Assembly, temple_wall_proxy};

pub const REACH: f32 = 24.;

pub struct Bay {
    pub plaster: bool,
    pub parts: Vec<usize>,
    pub top: f32,
}

pub fn bay(f: &MapFile, i: usize) -> Option<Bay> {
    if !temple_wall_proxy(f, i) || f.design.removed.solids.contains(&i) {
        return None;
    }
    let s = &f.solids[i];
    let plaster = s.size[2] == 0.8;
    let depth = if plaster { 0.705 } else { 0.055 };
    let inv = Quat::from_array(s.rot).normalize().inverse();
    let mut parts = Vec::new();
    for (j, d) in f.decorations.iter().enumerate() {
        let local = inv * (Vec3::from(d.pos) - Vec3::from(s.pos));
        if local.x.abs() > s.size[0] * 0.5 - 0.025
            || local.y.abs() > s.size[1] * 0.5 + 0.01
            || local.z.abs() > depth
        {
            continue;
        }
        if !static_detail(d)
            || f.design.removed.decorations.contains(&j)
            || f.design
                .objects
                .values()
                .any(|g| g.decorations.contains(&j))
        {
            return None;
        }
        parts.push(j);
    }
    // Fail closed on ambiguous intersections or incomplete courses.
    if !parts.windows(2).all(|p| p[1] == p[0] + 1) {
        return None;
    }
    let textures: Vec<_> = parts
        .iter()
        .map(|&j| f.decorations[j].material.texture.as_ref())
        .collect::<Option<_>>()?;
    use Texture::*;
    if plaster {
        let ridge = parts.get(4).map(|&j| &f.decorations[j])?;
        if (ridge.pos[1] + ridge.size[1] * 0.5 - s.pos[1] - s.size[1] * 0.5).abs() > 0.001
            || !matches!(
                textures.as_slice(),
                [
                    Granite, Limewash, RoofTile, RoofTile, RoofTile, RoofTile, RoofTile, Soil,
                    Soil, Soil
                ] | [
                    Granite, Limewash, RoofTile, RoofTile, RoofTile, RoofTile, RoofTile, Soil,
                    Soil, Soil, Wood
                ]
            )
        {
            return None;
        }
    } else {
        let (last, blocks) = textures.split_last()?;
        if **last != Soil
            || blocks.len() < 2
            || !blocks.iter().all(|t| **t == Granite)
            || f.decorations[*parts.last()?].shape != Shape::Sphere
            || f.decorations[parts[blocks.len() - 1]].size[2] != 0.42
        {
            return None;
        }
    }
    Some(Bay {
        plaster,
        parts,
        top: s.pos[1] + s.size[1] * 0.5,
    })
}

pub fn edit(f: &mut MapFile, indices: Vec<usize>, top: Option<f32>) -> Result<(), String> {
    let mut members = Assembly::default();
    if !(1..=16).contains(&indices.len()) {
        return Err("Select 1 to 16 wall bays".into());
    }
    let mut changes = Vec::new();
    for i in indices {
        let b = bay(f, i).ok_or("Select an intact stone or plaster wall bay")?;
        if !members.solids.insert(i) || b.parts.iter().any(|&j| !members.decorations.insert(j)) {
            return Err("Duplicate or overlapping bays".into());
        }
        if let Some(y) = top {
            let dy = y - b.top;
            let s = &f.solids[i];
            if !b.plaster || !dy.is_finite() || dy.abs() > 1. || s.size[1] + dy < 2.3 {
                return Err("Adjust plaster ridges by at most one metre above the footing".into());
            }
            changes.push((i, b.parts, dy));
        }
    }
    for (i, parts, dy) in changes {
        let s = &mut f.solids[i];
        s.size[1] += dy;
        s.pos[1] += dy * 0.5;
        for j in parts {
            let d = &mut f.decorations[j];
            match d.material.texture {
                Some(Texture::RoofTile) => d.pos[1] += dy,
                Some(Texture::Limewash | Texture::Wood) => {
                    let h = d.size[1];
                    d.pos[1] += dy * 0.5;
                    d.size[1] += dy;
                    if let Some(rep) = &mut d.texture_repeats {
                        rep[1] *= d.size[1] / h
                    }
                }
                _ => {}
            }
        }
    }
    if top.is_none() {
        f.decals.retain(|d| !members.contains(d.target));
        f.design.removed.solids.extend(members.solids);
        f.design.removed.decorations.extend(members.decorations);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn temple_wall_edits_remove_collision_and_level_the_ridge_with_undo() {
        let read = || {
            serde_json::from_slice::<MapFile>(include_bytes!("../assets/maps/temple.map.json"))
                .unwrap()
        };
        let original = read();
        let mut session =
            EditorSession::from_map_file(Level::Castle, PathBuf::new(), read()).unwrap();
        let mut map = original.to_range(Level::Castle).unwrap();
        let mut live = Live::default();
        let player = Player::default();
        let corner: Vec<_> = (238..244).chain(260..264).collect();
        let eyes = [vec3(-73.03, 9.26, -25.15), vec3(71.56, 5.49, -10.68)];
        let edits = [
            serde_json::json!({"operation":{"kind":"remove_wall","indices":corner}}),
            serde_json::json!({"operation":{"kind":"level_wall","indices":[294,295],"top_m":3.08}}),
        ];
        for (eye, edit) in eyes.into_iter().zip(edits) {
            let patch: Patch = serde_json::from_value(edit).unwrap();
            #[cfg(feature = "client")]
            let draft = preview(
                &session,
                &map,
                &player,
                eye,
                Vec3::NEG_Z,
                usize::MAX,
                &patch,
            )
            .unwrap();
            live.offline(
                &mut session,
                &mut map,
                &player,
                eye,
                Vec3::NEG_Z,
                usize::MAX,
                Some(patch),
            )
            .unwrap();
            #[cfg(feature = "client")]
            assert_eq!(draft.4, map.4);
        }
        let f = &session.file;
        assert_eq!(f.design.removed.decorations.len(), 53);
        assert!(corner.iter().all(|&i| map.0[i].disabled));
        assert!(!map.0[244].disabled);
        for i in [294, 295] {
            let b = bay(f, i).unwrap();
            assert!((b.top - 3.08).abs() < 0.001);
            assert!((f.decorations[b.parts[4]].pos[1] + 0.08 - b.top).abs() < 0.001);
            assert!(
                (f.solids[i].pos[1] - f.solids[i].size[1] * 0.5 - original.solids[i].pos[1]
                    + original.solids[i].size[1] * 0.5)
                    .abs()
                    < 0.001
            );
        }
        for eye in eyes.into_iter().rev() {
            live.offline(
                &mut session,
                &mut map,
                &player,
                eye,
                Vec3::NEG_Z,
                usize::MAX,
                Some(Patch {
                    step: Some(-1),
                    ..default()
                }),
            )
            .unwrap();
        }
        assert_eq!(session.file.design, original.design);
        assert_eq!(session.file.solids, original.solids);
        assert_eq!(session.file.decorations, original.decorations);
    }
}
