//! Pick visual surfaces independently of the bullet/collision ray.
use crate::sim::maps::{DecalFace, DecalTarget, MapFile};
use bevy::prelude::*;
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Component)]
pub(crate) struct DetailIndex(pub usize);

pub fn id(file: &MapFile, t: DecalTarget) -> String {
    file.design
        .objects
        .iter()
        .find(|(_, g)| g.contains(t))
        .map(|(k, _)| k.clone())
        .unwrap_or_else(|| match t {
            DecalTarget::Solid(i) => format!("solid-{i}"),
            DecalTarget::Decoration(i) => format!("detail-{i}"),
        })
}

// Inverse-transform the ray, without normalizing, to retain world distances.
fn bounds(origin: Vec3, dir: Vec3, half: Vec3, max: f32) -> Option<(f32, Vec3)> {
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
fn triangles(mesh: &Mesh, eye: Vec3, dir: Vec3, mut best: f32) -> Option<(f32, Vec3)> {
    let pos = mesh.attribute(Mesh::ATTRIBUTE_POSITION)?.as_float3()?;
    let mut hit = None;
    let mut test = |a: usize, b: usize, c: usize| {
        let [a, b, c] = [a, b, c].map(|i| Vec3::from(pos[i]));
        let n = (b - a).cross(c - a);
        let denom = n.dot(dir);
        if denom >= -1e-10 {
            return;
        }
        let t = n.dot(a - eye) / denom;
        if t < 0. || t >= best {
            return;
        }
        let p = eye + t * dir;
        if [(a, b), (b, c), (c, a)]
            .into_iter()
            .all(|(x, y)| (y - x).cross(p - x).dot(n) >= -1e-10)
        {
            best = t;
            hit = Some((t, n.normalize()));
        }
    };
    if let Some(idx) = mesh.indices() {
        let mut it = idx.iter();
        while let (Some(a), Some(b), Some(c)) = (it.next(), it.next(), it.next()) {
            test(a, b, c);
        }
    } else {
        for i in (0..pos.len() / 3).map(|i| i * 3) {
            test(i, i + 1, i + 2);
        }
    }
    hit
}

pub fn pick(
    file: &MapFile,
    eye: Vec3,
    dir: Vec3,
    meshes: &Assets<Mesh>,
    details: &Query<(&DetailIndex, &Mesh3d)>,
) -> Option<Value> {
    use DecalFace::*;
    let handles: HashMap<_, _> = details.iter().map(|(i, m)| (i.0, m)).collect();
    let mut best = 250.;
    let mut result = None;
    let mut consider = |target: DecalTarget,
                        center: Vec3,
                        rot: Quat,
                        size: Vec3,
                        mesh: Option<&Mesh>| {
        let local = rot.inverse() * (eye - center);
        let ray = rot.inverse() * dir;
        let Some((mut t, mut n)) = bounds(local, ray, size * 0.5, best) else {
            return;
        };
        if let Some(mesh) = mesh {
            let Some((distance, normal)) = triangles(mesh, local / size, ray / size, best) else {
                return;
            };
            t = distance;
            n = (normal / size).normalize();
        }
        if n == Vec3::ZERO || t >= best {
            return;
        }
        best = t;
        let face = [Front, Back, Top, Bottom, Right, Left]
            .into_iter()
            .max_by(|a, b| {
                let score = |f: DecalFace| {
                    let (r, u) = f.axes();
                    n.dot(r.cross(u))
                };
                score(*a).total_cmp(&score(*b))
            })
            .unwrap();
        let (r, u) = face.axes();
        let p = local + t * ray;
        result = Some(
            json!({"target":target,"face":face,"offset":[r.dot(p),u.dot(p)],"face_size":[size.dot(r).abs(),size.dot(u).abs()],"point":eye+t*dir,"normal":rot*n,"distance_m":t,"id":id(file,target)}),
        );
    };
    for (i, s) in file.solids.iter().enumerate() {
        if s.texturable() && !file.design.removed.solids.contains(&i) {
            consider(
                DecalTarget::Solid(i),
                s.pos.into(),
                Quat::from_array(s.rot),
                s.size.into(),
                None,
            );
        }
    }
    for (i, d) in file.decorations.iter().enumerate() {
        if file.design.removed.decorations.contains(&i) || !crate::net::editing::static_detail(d) {
            continue;
        }
        let mesh = handles.get(&i).and_then(|h| meshes.get(&h.0));
        if mesh.is_none() && d.shape != crate::sim::maps::Shape::Box {
            continue;
        }
        consider(
            DecalTarget::Decoration(i),
            d.pos.into(),
            Quat::from_array(d.rot),
            d.size.into(),
            mesh,
        );
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn surface_pick_ignores_empty_cylinder_corners() {
        let mesh = Mesh::from(Cylinder::new(0.5, 1.));
        assert!(triangles(&mesh, Vec3::new(0.45, 2., 0.45), -Vec3::Y, 10.).is_none());
        let (t, n) = triangles(&mesh, Vec3::Y * 2., -Vec3::Y, 10.).unwrap();
        assert_eq!((t, n), (1.5, Vec3::Y));
    }
}
