//! Survey the pinned hit, not the player's current position. Only report
//! surfaces on the same side of collision geometry as the survey origin.
use super::*;
use crate::sim::maps::{DecalFace, DecalTarget, MAX_DECALS};

pub fn survey(file: &MapFile, map: &Range, hit: Hit, radius: f32, pin: &Value) -> Value {
    let center = hit.point;
    let origin = center + hit.normal * 0.1;
    let clear = |p: Vec3| {
        let v = p - origin;
        v.length() < 0.03 || map.ray(origin, v.normalize(), v.length() - 0.02).is_none()
    };
    let mut walls = Vec::new();
    // A collision-only wall can still have an imported skin under the pin.
    if let Ok(target @ DecalTarget::Mesh { point, normal, .. }) =
        serde_json::from_value(pin.clone())
        && normal[1].abs() < 0.25
        && !file.decals.iter().any(|d| d.target == target)
    {
        let span = (radius - center.distance(Vec3::from(point))) * 0.7;
        if span >= 0.25 {
            walls.push((
                0.,
                json!({"target":target,"face":"front","material":hit.name,"point":point,
                "min":[-span,-span],"max":[span,span]}),
            ));
        }
    }
    let mut proxies = 0;
    for (i, s) in file.solids.iter().enumerate() {
        if file.design.removed.solids.contains(&i) || s.distance_to(center) > radius {
            continue;
        }
        if s.collision_only {
            proxies += 1;
            continue;
        }
        let rot = Quat::from_array(s.rot).normalize();
        if !editable(s) || (rot * Vec3::Y).y < 0.999 || s.size[1] < 0.8 {
            continue;
        }
        let size = Vec3::from_array(s.size);
        let local = rot.inverse() * (origin - Vec3::from_array(s.pos));
        for face in [
            DecalFace::Front,
            DecalFace::Back,
            DecalFace::Left,
            DecalFace::Right,
        ] {
            let (r, u) = face.axes();
            let n = r.cross(u);
            let half = size.dot(n).abs() * 0.5;
            let width = size.dot(r).abs();
            if local.dot(n) <= half || width < 0.6 {
                continue;
            }
            let target = DecalTarget::Solid(i);
            if file
                .decals
                .iter()
                .any(|d| d.target == target && d.face == face)
            {
                continue;
            }
            // Clip the usable rectangle to a square inside the survey sphere.
            let depth = (rot.inverse() * (center - Vec3::from_array(s.pos))).dot(n) - half;
            let span = ((radius * radius - depth * depth).max(0.) * 0.5).sqrt();
            let c = rot.inverse() * (center - Vec3::from_array(s.pos));
            let mid = Vec2::new(c.dot(r), c.y);
            let extent = Vec2::new(width, size.y) * 0.5;
            let lo = (mid - Vec2::splat(span)).max(-extent);
            let hi = (mid + Vec2::splat(span)).min(extent);
            if (hi - lo).min_element() < 0.5 {
                continue;
            }
            let xy = (lo + hi) * 0.5;
            let point = Vec3::from_array(s.pos) + rot * (n * half + r * xy.x + u * xy.y);
            if clear(point) {
                walls.push((point.distance(center),json!({"target":target,"face":face,"material":s.name,"point":point,"min":lo,"max":hi,"height":size.y})));
            }
        }
    }
    walls.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut sites = Vec::new();
    let step = (radius / 5.).max(0.65);
    for x in -5..=5 {
        for z in -5..=5 {
            let sample = center + Vec3::new(x as f32 * step, 0., z as f32 * step);
            let Some(h) = map.ray(sample + Vec3::Y * 0.35, -Vec3::Y, 3.35) else {
                continue;
            };
            if h.normal.y < 0.9999
                || h.point.distance(center) + 0.3 > radius
                || !clear(h.point + Vec3::Y * 0.15)
            {
                continue;
            }
            // Reject ledges, steps and unsupported corners.
            if [-0.22, 0.22].into_iter().all(|dx| {
                [-0.22, 0.22].into_iter().all(|dz| {
                    map.ray(h.point + Vec3::new(dx, 0.25, dz), -Vec3::Y, 0.27)
                        .is_some_and(|p| {
                            (p.point.y - h.point.y).abs() < 0.004 && p.normal.y > 0.9999
                        })
                })
            }) {
                sites.push(json!({"point":h.point,"material":h.name}));
            }
        }
    }
    json!({"center":center,"radius_m":radius,"collision_proxies":proxies,"walls":walls.into_iter().take(32).map(|(_,v)|v).collect::<Vec<_>>(),"sites":sites,
        "remaining_decals":MAX_DECALS.saturating_sub(file.decals.len()),"remaining_details":crate::sim::maps::MAX_DECORATIONS.saturating_sub(file.decorations.len())})
}
