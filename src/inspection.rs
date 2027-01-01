//! Camera and map inspection shared by the rendered and headless designers.
use super::{MapFile, Player, Range, counts, editable, movable};
use crate::sim::{
    Hit,
    maps::{DecalTarget, SceneObject},
};
use bevy::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};
use std::fs;
#[path = "area_design.rs"]
mod area_design;
pub use area_design::survey;
/// Keep F7 and headless MCP labels aligned with accepted timeline changes.
pub fn record_history(log: &mut Vec<String>, cursor: &mut usize, step: i8, label: String) {
    match step {
        super::NEW_STEP => {
            log.truncate(*cursor);
            log.push(label);
            if log.len() > super::HISTORY_LIMIT {
                log.remove(0);
            }
            *cursor = log.len();
        }
        super::DELETE_STEP if *cursor > 0 => {
            *cursor -= 1;
            log.remove(*cursor);
        }
        -1 => *cursor = cursor.saturating_sub(1),
        1 => *cursor = (*cursor + 1).min(log.len()),
        _ => {}
    }
}

/// Mirror the server's per-layer undo labels. A shared change can invalidate
/// the slot indices that an alternative's earlier edits addressed.
#[derive(Default)]
pub struct LayerLogs {
    saved: std::collections::BTreeMap<String, ([u8; 32], Vec<String>, usize)>,
}

pub struct DepartingLayer(String, [u8; 32]);

impl LayerLogs {
    pub fn leaving(file: &mut MapFile) -> Option<DepartingLayer> {
        Some(DepartingLayer(
            super::active_layer(file).to_owned(),
            super::view_hash(file).ok()?,
        ))
    }

    pub fn switch(
        &mut self,
        DepartingLayer(from, previous): DepartingLayer,
        to: &mut MapFile,
        log: &mut Vec<String>,
        cursor: &mut usize,
    ) {
        let name = super::active_layer(to).to_owned();
        if from == name {
            return;
        }
        if !super::layer_names(to).contains(&from) {
            // Promotion keeps the active timeline and replaces the old base.
            self.saved.remove(&name);
            return;
        }
        self.saved
            .insert(from, (previous, std::mem::take(log), *cursor));
        *cursor = 0;
        if let Some((hash, labels, pos)) = self.saved.remove(&name)
            && super::view_hash(to).ok() == Some(hash)
        {
            *log = labels;
            *cursor = pos;
        }
    }
}

/// A camera for one screenshot. Without `eye` or orbit fields the capture
/// shows the player's own view. Angles in degrees, distances in metres.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct CaptureView {
    pub eye: Option<Vec3>,
    pub look_at: Option<Vec3>,
    pub orbit_yaw_deg: Option<f32>,
    pub orbit_pitch_deg: Option<f32>,
    pub distance_m: Option<f32>,
    pub fov_deg: Option<f32>,
    #[serde(default)]
    pub show_weapon: bool,
}

/// Furthest a screenshot camera may stand from the player's eye.
const CAPTURE_REACH: f32 = 40.;
pub fn write_reply(dir: &std::path::Path, id: u64, result: Value) -> std::io::Result<()> {
    let tmp = dir.join("reply.tmp");
    fs::write(&tmp, json!({"id":id,"result":result}).to_string())?;
    fs::rename(tmp, dir.join("reply"))
}

/// Resolve a requested view against the current camera and pin.
pub fn capture_pose(
    view: &CaptureView,
    camera: &Transform,
    fov: f32,
    pin: Option<Vec3>,
    aim: Option<Vec3>,
) -> Result<Option<(Transform, f32)>, String> {
    let fov_deg = view.fov_deg.unwrap_or(fov.to_degrees());
    if !(20.0..=110.).contains(&fov_deg) {
        return Err("Use fov_deg from 20 to 110".into());
    }
    let orbit =
        view.orbit_yaw_deg.is_some() || view.orbit_pitch_deg.is_some() || view.distance_m.is_some();
    if view.eye.is_some() && orbit {
        return Err("Give either eye or orbit fields, not both".into());
    }
    if view.eye.is_none() && !orbit && view.look_at.is_none() && view.fov_deg.is_none() {
        return Ok(None);
    }
    let here = camera.translation;
    let target = view
        .look_at
        .or(pin)
        .or(aim)
        .unwrap_or(here + *camera.forward() * 10.);
    let eye = if let Some(eye) = view.eye {
        eye
    } else if orbit {
        let away = here - target;
        let flat = Vec3::new(away.x, 0., away.z);
        let start = if flat.length() > 0.01 {
            flat.normalize()
        } else {
            -camera.forward().with_y(0.).normalize_or(Vec3::Z)
        };
        let current_pitch = away
            .normalize_or(Vec3::Y)
            .y
            .clamp(-1., 1.)
            .asin()
            .to_degrees();
        let pitch = view.orbit_pitch_deg.unwrap_or(current_pitch);
        if !(-80.0..=89.).contains(&pitch) {
            return Err("Use orbit_pitch_deg from -80 to 89".into());
        }
        let distance = view.distance_m.unwrap_or(away.length().clamp(1., 30.));
        if !(0.3..=CAPTURE_REACH).contains(&distance) {
            return Err(format!("Use distance_m from 0.3 to {CAPTURE_REACH}"));
        }
        let yaw = Quat::from_rotation_y(view.orbit_yaw_deg.unwrap_or(0.).to_radians());
        let horizontal = yaw * start;
        let p = pitch.to_radians();
        target + (horizontal * p.cos() + Vec3::Y * p.sin()) * distance
    } else {
        here
    };
    if !eye.is_finite() || !target.is_finite() {
        return Err("Use finite coordinates".into());
    }
    if eye.distance(here) > CAPTURE_REACH {
        return Err(format!(
            "Keep the camera within {CAPTURE_REACH} m of the player"
        ));
    }
    let mut pose = Transform::from_translation(eye);
    if view.look_at.is_some() || orbit || view.eye.is_some() {
        if eye.distance(target) < 0.05 {
            return Err("Place the camera away from the target".into());
        }
        let up = if (target - eye).normalize().y.abs() > 0.999 {
            Vec3::Z
        } else {
            Vec3::Y
        };
        pose.look_at(target, up);
    } else {
        pose.rotation = camera.rotation;
    }
    Ok(Some((pose, fov_deg.to_radians())))
}

pub fn object_ids(file: &crate::sim::maps::MapFile, i: usize) -> Vec<usize> {
    let s = &file.solids[i];
    if s.name == "chair"
        && file
            .solids
            .get(i + 1..i + 6)
            .is_some_and(|group| group.iter().all(|p| p.name == "chair_part"))
    {
        (i..i + 6).collect()
    } else {
        vec![i]
    }
}

/// Everything the agent can see near the pin. `anchor` is the aimed detail or
/// the hit, the point `modify` measures its 6 m from. `baseline` holds the
/// solid, detail and plant counts when this editing session began, so
/// additions made since can be told apart.
pub fn pinned_object(
    objects: &std::collections::BTreeMap<String, SceneObject>,
    hit: Option<Hit>,
) -> Option<(&str, &SceneObject)> {
    let surface = hit?.surface;
    objects
        .iter()
        .find(|(_, object)| !object.removed && object.solid == surface)
        .map(|(id, object)| (id.as_str(), object))
}

pub fn nearby(
    file: &crate::sim::maps::MapFile,
    eye: Vec3,
    anchor: Option<Vec3>,
    baseline: [usize; 3],
) -> Value {
    use crate::net::editing::static_detail;
    let mut props = Vec::new();
    let mut others = Vec::new();
    for (i, p) in file.decorations.iter().enumerate() {
        if file.design.removed.decorations.contains(&i) {
            continue;
        }
        let pos = Vec3::from_array(p.pos);
        let from_anchor = anchor.map_or(f32::INFINITY, |a| a.distance(pos));
        let added = i >= baseline[1];
        if from_anchor <= 6. && static_detail(p) {
            props.push((from_anchor, i, p, added));
        } else if eye.distance(pos) <= 18. {
            others.push((eye.distance(pos), i, p, added));
        }
    }
    props.sort_by(|a, b| a.0.total_cmp(&b.0));
    others.sort_by(|a, b| a.0.total_cmp(&b.0));
    let decorations: Vec<_> = props.into_iter().take(128).map(|(_,i,p,added)| json!({
        "id":surface_id(file,DecalTarget::Decoration(i)), "member_id":format!("detail-{i}"),
        "index":i, "capabilities":["modify","transform","delete","replace"],
        "shape":p.shape, "pos":p.pos, "size":p.size, "rot":p.rot,
        "color":p.material.color, "texture":p.material.texture, "opacity":p.material.opacity, "added":added
    })).collect();
    // Other static details can still be selected through the assembly tools.
    let other_details: Vec<_> = others.into_iter().take(64).map(|(d,i,p,added)| json!({
        "id":surface_id(file,DecalTarget::Decoration(i)), "member_id":format!("detail-{i}"),
        "index":i, "capabilities":if static_detail(p) {vec!["transform","delete","replace"]}else{vec!["landscape"]},
        "shape":p.shape, "pos":p.pos, "size":p.size, "color":p.material.color,
        "foliage":p.sway.is_some(), "distance_m":d, "added":added
    })).collect();
    let mut plants: Vec<_> = file
        .scenery
        .iter()
        .enumerate()
        .map(|(i, p)| (eye.distance(Vec3::from_array(p.pos)), i, p))
        .filter(|(d, ..)| *d <= 18.)
        .collect();
    plants.sort_by(|a, b| a.0.total_cmp(&b.0));
    let plants:Vec<_>=plants.into_iter().take(24).map(|(d,i,p)|json!({"id":format!("plant-{i}"),"index":i,"capabilities":["landscape"],"name":p.name,"rot":p.rot,"pos":p.pos,"scale":p.scale,"distance_m":d,"added":i>=baseline[2]})).collect();
    let [solids, details, scenery] = counts(file);
    let added = json!({
        "solids": solids.saturating_sub(baseline[0]),
        "details": details.saturating_sub(baseline[1]),
        "plants": scenery.saturating_sub(baseline[2]),
        "first_ids": {"solid": baseline[0], "detail": baseline[1], "plant": baseline[2]},
    });
    let compounds = super::compound::nearby(file, eye, anchor);
    let mut objects = Vec::new();
    for (i, s) in file.solids.iter().enumerate() {
        let d = eye.distance(Vec3::from_array(s.pos));
        if s.distance_to(eye) <= 18.
            && !s.collision_only
            && !file.design.removed.solids.contains(&i)
        {
            let mut capabilities = Vec::new();
            if movable(s) {
                capabilities.extend(["transform", "delete", "replace"]);
            }
            if s.texturable() {
                capabilities.push("set_new_texture");
            }
            if editable(s) {
                capabilities.push("surface");
            }
            objects.push((s.distance_to(eye),json!({
                "id":surface_id(file,DecalTarget::Solid(i)), "member_id":format!("solid-{i}"),
                "index":i,"capabilities":capabilities,"indices":object_ids(file,i),"name":s.name,
                "pos":s.pos,"size":s.size,"rot":s.rot,"movable":d<=18. && movable(s),
                "texturable":s.texturable(),"wall":editable(s),"added":i>=baseline[0]
            })));
        }
    }
    let mut models = Vec::new();
    for (i, m) in file.models.iter().enumerate() {
        let d = eye.distance(Vec3::from_array(m.pos));
        if d <= 18. {
            models.push((d,json!({"id":format!("model-{i}"),"index":i,"capabilities":["landscape"],"model":m.name,"glb":m.name.file(),"pos":m.pos,"rot":m.rot,"scale":m.scale,"movable":false})));
        }
    }
    let scene_objects = file
        .scene_objects
        .iter()
        .filter(|(_, object)| !object.removed)
        .filter_map(|(id, object)| {
            let solid = &file.solids[object.solid];
            let distance = solid.distance_to(eye);
            (distance <= 18.).then(|| (distance, json!({"id":id,"capabilities":["remove","replace"],"label":object.label,"pos":solid.pos,"size":solid.size,"distance_m":distance})))
        })
        .collect();
    let nearest = |mut entries: Vec<(f32, Value)>| {
        entries.sort_by(|a, b| a.0.total_cmp(&b.0));
        entries
            .into_iter()
            .take(24)
            .map(|(_, v)| v)
            .collect::<Vec<_>>()
    };
    let center = anchor.unwrap_or(eye);
    let terrain=file.terrain.as_ref().map(|t|{
        let mut samples=Vec::new();
        let col=((center.x-t.origin[0])/t.cell_size).round() as i64;
        let row=((center.z-t.origin[1])/t.cell_size).round() as i64;
        for z in row.saturating_sub(8).max(0)..=row.saturating_add(8).min(t.rows as i64-1){
            for x in col.saturating_sub(8).max(0)..=col.saturating_add(8).min(t.cols as i64-1){
                let index=z as usize*t.cols+x as usize;
                samples.push(json!({"index":index,"height":t.heights[index],"wear":t.wear.get(index).copied().unwrap_or_default()}));
            }
        }
        json!({"origin":t.origin,"cell_size":t.cell_size,"cols":t.cols,"rows":t.rows,"samples":samples})
    });
    let lights: Vec<_> = file
        .lights
        .iter()
        .enumerate()
        .filter(|(_, l)| center.distance(Vec3::from_array(l.pos)) <= 18.)
        .map(|(i, l)| json!({"id":format!("light-{i}"),"value":l}))
        .collect();
    json!({"terrain":terrain,"lights":lights,"compounds":compounds,"remaining_solids":crate::sim::maps::MAX_SOLIDS.saturating_sub(file.solids.len()),"remaining_decorations":crate::sim::maps::MAX_DECORATIONS.saturating_sub(file.decorations.len()),"decorations":decorations,"other_details":other_details,"plants":plants,"added_this_session":added,"radius_m":18,"objects":nearest(objects),"models":nearest(models),"scene_objects":nearest(scene_objects),"visual_scene":file.visual_scene})
}

pub fn view(map: &Range, player: &Player, origin: Vec3, dir: Vec3, hit: Option<Hit>) -> Value {
    let object = pinned_object(&map.5.scene_objects, hit).map(
        |(id, object)| json!({"id":id,"capabilities":["remove","replace"],"label":object.label}),
    );
    json!({"scene_object":object,"hit_index":hit.map(|h|h.surface),"map":map.5.name,"revision":map.4.or_else(||crate::sim::maps::revision(map.3).ok()),"feet":player.feet.to_array(),"eye":origin.to_array(),
                "forward":dir.to_array(),"hit":hit.map(|h|json!({"point":h.point.to_array(),"normal":h.normal.to_array(),"surface":h.name,"distance_m":origin.distance(h.point)}))})
}

pub fn catalog(f: &MapFile, ticket: u64, start: usize) -> Value {
    json!({"selection":ticket,"offset":start,"texture_variations":f.texture_variations,
                        "assemblies":f.design.objects.iter().skip(start).take(16).map(|(id,g)|json!({"id":id,"solids":g.solids.iter().take(128).collect::<Vec<_>>(),"decorations":g.decorations.iter().take(128).collect::<Vec<_>>(),"count":g.solids.len()+g.decorations.len()})).collect::<Vec<_>>(),
                        "decals":f.decals.iter().enumerate().skip(start).take(16).map(|(i,d)|json!({"index":i,"value":d})).collect::<Vec<_>>(),
                        "finishes":f.design.finishes.iter().map(|(id,m)|json!({"id":id,"texture":m.texture,"custom":m.jpeg.is_some(),"roughness":m.roughness,"metallic":m.metallic})).collect::<Vec<_>>()})
}
pub fn surface_id(file: &MapFile, t: DecalTarget) -> String {
    file.design
        .objects
        .iter()
        .find(|(_, g)| g.contains(t))
        .map(|(k, _)| k.clone())
        .unwrap_or_else(|| match t {
            DecalTarget::Mesh {
                model, primitive, ..
            } => model.map_or_else(
                || format!("scene-{primitive}"),
                |i| format!("model-{i}-{primitive}"),
            ),
            DecalTarget::Solid(i) => format!("solid-{i}"),
            DecalTarget::Decoration(i) => format!("detail-{i}"),
        })
}

// Inverse-transform the ray, without normalizing, to retain world distances.
pub fn bounds(origin: Vec3, dir: Vec3, half: Vec3, max: f32) -> Option<(f32, Vec3)> {
    let (mut near, mut far) = (0., max);
    let mut normal = Vec3::ZERO;
    for axis in 0..3 {
        if dir[axis].abs() < 1e-8 {
            if origin[axis].abs() > half[axis] {
                return None;
            }
            continue;
        }
        let a = (-half[axis] - origin[axis]) / dir[axis];
        let b = (half[axis] - origin[axis]) / dir[axis];
        if a.min(b) > near {
            near = a.min(b);
            normal = Vec3::ZERO;
            normal[axis] = -dir[axis].signum();
        }
        far = far.min(a.max(b));
        if far < near {
            return None;
        }
    }
    Some((near, normal))
}
pub fn triangle_hit(
    [a, b, c]: [Vec3; 3],
    eye: Vec3,
    dir: Vec3,
    best: f32,
    two_sided: bool,
) -> Option<(f32, Vec3)> {
    let n = (b - a).cross(c - a);
    let denom = n.dot(dir);
    if denom.abs() < 1e-10 || (!two_sided && denom > 0.) {
        return None;
    }
    let t = n.dot(a - eye) / denom;
    if t < 0. || t >= best {
        return None;
    }
    let p = eye + t * dir;
    if [(a, b), (b, c), (c, a)]
        .into_iter()
        .all(|(x, y)| (y - x).cross(p - x).dot(n) >= -1e-10)
    {
        return Some((t, -denom.signum() * n.normalize()));
    }
    None
}
pub fn mesh_target(
    file: &MapFile,
    model: Option<usize>,
    primitive: usize,
    point: Vec3,
    normal: Vec3,
    collision: Option<Hit>,
) -> DecalTarget {
    // A rounded board can slope sharply at a seam. Use the backing
    // plane for projection while keeping the actual visual hit point.
    let axis = collision
        .filter(|h| {
            h.point.distance(point) < 0.08
                && h.normal.dot(normal) > 0.75
                && file.solids.get(h.surface).is_some_and(|s| s.collision_only)
        })
        .map_or(normal, |h| h.normal);
    DecalTarget::Mesh {
        model,
        primitive,
        point: point.into(),
        normal: axis.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{DELETE_STEP, NEW_STEP};
    use super::record_history;

    #[test]
    fn history_labels_roll_over_and_branch_at_the_cursor() {
        let (mut log, mut cursor) = (Vec::new(), 0);
        for i in 1..=101 {
            record_history(&mut log, &mut cursor, NEW_STEP, i.to_string());
        }
        assert_eq!((log.len(), cursor, log[0].as_str()), (100, 100, "2"));
        for _ in 0..100 {
            record_history(&mut log, &mut cursor, -1, String::new());
        }
        assert_eq!(cursor, 0);
        for _ in 0..99 {
            record_history(&mut log, &mut cursor, 1, String::new());
        }
        assert_eq!(cursor, 99);
        record_history(&mut log, &mut cursor, DELETE_STEP, String::new());
        assert_eq!(log[cursor], "101");
        record_history(&mut log, &mut cursor, NEW_STEP, "branch".into());
        assert_eq!((log.len(), cursor, log[98].as_str()), (99, 99, "branch"));
    }
}
