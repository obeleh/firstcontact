//! Edit collision-backed scenery without guessing ownership from proximity.
//! Inspection suggests local candidates. Only explicitly named pieces change.
use super::*;
use crate::sim::maps::design_data::{Assembly, compound_proxy};

pub const REACH: f32 = 24.;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Component {
    pub solid: usize,
    /// All details to remove, or vertical bodies to resize about their feet.
    pub parts: Vec<usize>,
    /// Trim to move rigidly with the top when resizing.
    #[serde(default)]
    pub translate: Vec<usize>,
}

fn available(f: &MapFile, i: usize) -> bool {
    compound_proxy(f, i) && !f.design.removed.solids.contains(&i)
}

/// Project the detail's oriented box into the collision box frame. Allow
/// small joints and projecting trim but reject pieces spanning other bays.
fn fit(f: &MapFile, s: &SolidData, j: usize) -> Option<(Vec3, Vec3)> {
    let d = f.decorations.get(j)?;
    let inv = Quat::from_array(s.rot).normalize().inverse();
    let local = inv * (Vec3::from(d.pos) - Vec3::from(s.pos));
    let half = Vec3::from(s.size) * 0.5;
    let trim = half.x.min(half.z).min(0.5);
    let extent = half + Vec3::new(trim, 0.05, trim);
    if local.abs().cmpgt(extent).any()
        || !static_detail(d)
        || f.design.removed.decorations.contains(&j)
        || f.design
            .objects
            .values()
            .any(|g| g.decorations.contains(&j))
    {
        return None;
    }
    let axes = Mat3::from_quat(inv * Quat::from_array(d.rot).normalize());
    let radius = axes.abs() * Vec3::from(d.size) * 0.5;
    if (local.abs() + radius).cmpgt(extent).any() {
        return None;
    }
    Some((local, radius))
}

fn upright(d: &Decoration) -> bool {
    d.rot[0] == 0. && d.rot[2] == 0.
}

#[cfg(feature = "client")]
pub fn nearby(f: &MapFile, eye: Vec3, anchor: Option<Vec3>) -> Vec<serde_json::Value> {
    use serde_json::json;
    let mut solids: Vec<_> = f
        .solids
        .iter()
        .enumerate()
        .filter(|(i, s)| available(f, *i) && s.distance_to(eye) <= REACH)
        .collect();
    let focus = anchor.unwrap_or(eye);
    solids.sort_by_key(|(_, s)| s.distance_to(focus).to_bits());
    let mut result = Vec::new();
    // Keep dense candidate lists within the bridge response budget.
    let mut budget = 768;
    for (i, s) in solids.into_iter().take(256) {
        let mut parts = Vec::new();
        for (j, d) in f.decorations.iter().enumerate() {
            if let Some((offset, radius)) = fit(f, s, j) {
                parts.push(json!({
                    "id":format!("detail-{j}"), "index":j, "offset":offset, "extent":radius*2.,
                    "shape":d.shape, "texture":d.material.texture, "upright":upright(d)
                }));
                if parts.len() > 64 {
                    break;
                }
            }
        }
        if (1..=64).contains(&parts.len()) {
            if parts.len() > budget {
                break;
            }
            budget -= parts.len();
            result.push(json!({
                "id":format!("solid-{i}"), "solid":i, "capabilities":if s.rot[0]==0. && s.rot[2]==0. {vec!["remove_compound","level_compound"]} else {vec!["remove_compound"]}, "pos":s.pos, "size":s.size, "rot":s.rot,
                "top_m":s.pos[1]+s.size[1]*0.5, "candidates":parts
            }));
        }
    }
    result
}

pub fn edit(f: &mut MapFile, components: Vec<Component>, top: Option<f32>) -> Result<(), String> {
    let mut members = Assembly::default();
    let limit = if top.is_some() { 16 } else { 256 };
    if !(1..=limit).contains(&components.len()) {
        return Err(format!("Select 1 to {limit} components"));
    }
    for c in &components {
        if !available(f, c.solid)
            || !members.solids.insert(c.solid)
            || c.parts.is_empty()
            || c.parts.len() + c.translate.len() > 64
            || (top.is_none() && !c.translate.is_empty())
        {
            return Err("Select distinct, editable components with 1 to 64 parts each".into());
        }
        let s = &f.solids[c.solid];
        let half = Vec3::from(s.size) * 0.5;
        if top.is_some() && (s.rot[0] != 0. || s.rot[2] != 0.) {
            return Err("Only upright collision boxes can be leveled".into());
        }
        let dy = top.map_or(0., |y| y - s.pos[1] - half.y);
        if !dy.is_finite() || dy.abs() > 1. || s.size[1] + dy <= 0. {
            return Err("Move the top by at most one metre and keep a positive height".into());
        }
        let mut low = half;
        let mut high = -half;
        for &j in c.parts.iter().chain(&c.translate) {
            let (offset, radius) = fit(f, s, j).ok_or("Select a local, ungrouped static detail")?;
            if !members.decorations.insert(j) {
                return Err("A detail can belong to only one component".into());
            }
            low = low.min(offset - radius);
            high = high.max(offset + radius);
            if top.is_some() {
                let d = &f.decorations[j];
                if c.translate.contains(&j) {
                    if offset.y < 0. || offset.y - radius.y + dy < -half.y {
                        return Err("Translate only upper trim above the base".into());
                    }
                } else if !upright(d) || d.size[1] + dy <= 0. {
                    return Err("Stretch only upright details with a positive final height".into());
                }
            }
        }
        // A small decal or a loose prop is insufficient evidence of an
        // assembly. Require a facing spanning the proxy and its upper edge.
        if (high - low).cmplt(half).any() || high.y < half.y * 0.75 {
            return Err("Include the visible body and top of each component".into());
        }
    }
    if let Some(y) = top {
        for c in components {
            let s = &mut f.solids[c.solid];
            let dy = y - s.pos[1] - s.size[1] * 0.5;
            s.size[1] += dy;
            s.pos[1] += dy * 0.5;
            for j in c.parts {
                let d = &mut f.decorations[j];
                let h = d.size[1];
                d.pos[1] += dy * 0.5;
                d.size[1] += dy;
                if let Some(rep) = &mut d.texture_repeats {
                    rep[1] *= d.size[1] / h
                }
            }
            for j in c.translate {
                f.decorations[j].pos[1] += dy;
            }
        }
    } else {
        assembly::remove_members(f, members);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compound_membership_is_explicit_across_materials_and_layouts() {
        let mut f =
            serde_json::from_slice::<MapFile>(include_bytes!("../assets/maps/temple.map.json"))
                .unwrap();
        f.id = "workshop".into();
        f.solids = vec![f.solids[294].clone()];
        f.solids[0].name = "metal".into();
        f.solids[0].size[2] = 1.2;
        f.decorations = f.decorations[2342..2352].iter().rev().cloned().collect();
        for d in &mut f.decorations {
            d.material.texture = None;
        }
        let mut distant = f.decorations[8].clone();
        distant.pos[0] += 5.;
        f.decorations.push(distant);
        #[cfg(feature = "client")]
        {
            let inspection = nearby(&f, f.solids[0].pos.into(), None);
            let candidates = inspection[0]["candidates"].as_array().unwrap();
            assert_eq!(candidates.len(), 10);
            assert_eq!(candidates[8]["index"], 8);
        }
        let body = || Component {
            solid: 0,
            parts: vec![8],
            translate: (3..=7).collect(),
        };
        let original = f.decorations.clone();
        let mut bad = body();
        bad.parts.push(10);
        assert!(edit(&mut f, vec![bad], Some(3.)).is_err());
        assert!(edit(&mut f, vec![body(), body()], Some(3.)).is_err());
        f.solids[0].name = "ground".into();
        assert!(edit(&mut f, vec![body()], Some(3.)).is_err());
        assert_eq!(f.decorations, original);
        f.solids[0].name = "metal".into();
        edit(&mut f, vec![body()], Some(3.)).unwrap();
        assert_eq!(f.decorations[9..], original[9..]);
        assert!(f.decorations[8].size[1] < original[8].size[1]);
        assert_eq!(f.decorations[5].size, original[5].size);
        assert!(f.decorations[5].pos[1] < original[5].pos[1]);
        edit(
            &mut f,
            vec![Component {
                solid: 0,
                parts: (0..10).collect(),
                translate: vec![],
            }],
            None,
        )
        .unwrap();
        assert!(f.design.removed.solids.contains(&0));
        assert!(!f.design.removed.decorations.contains(&10));
    }

    #[test]
    fn compound_edits_remove_collision_and_level_the_ridge_with_undo() {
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
        let starts = [
            1911, 1916, 1921, 1926, 1931, 1936, 1941, 2025, 2031, 2037, 2042, 2048,
        ];
        let components: Vec<_> = corner
            .iter()
            .enumerate()
            .map(|(k, &i)| {
                let start = if k < 6 { k } else { k + 1 };
                Component {
                    solid: i,
                    parts: (starts[start]..starts[start + 1]).collect(),
                    translate: vec![],
                }
            })
            .collect();
        let edits = [
            serde_json::json!({"operation":{"kind":"remove_compound","components":components}}),
            serde_json::json!({"operation":{"kind":"level_compound","components":[{"solid":294,"parts":[2343],"translate":[2344,2345,2346,2347,2348]},{"solid":295,"parts":[2353],"translate":[2354,2355,2356,2357,2358]}],"top_m":3.08}}),
        ];
        for (eye, edit) in eyes.into_iter().zip(edits) {
            #[cfg(feature = "client")]
            {
                let inspection = nearby(&session.file, eye, None);
                for component in edit["operation"]["components"].as_array().unwrap() {
                    let matched = inspection
                        .iter()
                        .find(|c| c["solid"] == component["solid"])
                        .expect("inspectable collision");
                    let candidates = matched["candidates"].as_array().unwrap();
                    for key in ["parts", "translate"] {
                        for index in component[key].as_array().into_iter().flatten() {
                            assert!(
                                candidates.iter().any(|d| d["index"] == *index),
                                "missing detail {index}"
                            );
                        }
                    }
                }
            }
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
        for (i, ridge) in [(294, 2346), (295, 2356)] {
            let top = f.solids[i].pos[1] + f.solids[i].size[1] * 0.5;
            assert!((top - 3.08).abs() < 0.001);
            assert!((f.decorations[ridge].pos[1] + 0.08 - top).abs() < 0.001);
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

#[cfg(test)]
#[test]
fn tilted_component_can_be_removed_but_never_leveled() {
    let mut f = serde_json::from_slice::<MapFile>(include_bytes!("../assets/maps/temple.map.json"))
        .unwrap();
    let d = &mut f.decorations[2343];
    let s = &mut f.solids[294];
    s.rot = Quat::from_rotation_z(0.35).to_array();
    d.rot = s.rot;
    d.pos = s.pos;
    d.size = s.size;
    let selected = || {
        vec![Component {
            solid: 294,
            parts: vec![2343],
            translate: vec![],
        }]
    };
    assert!(edit(&mut f, selected(), Some(3.)).is_err());
    edit(&mut f, selected(), None).unwrap();
    f.validate(Level::Castle).unwrap();
    assert!(f.to_range(Level::Castle).unwrap().0[294].disabled);
}
