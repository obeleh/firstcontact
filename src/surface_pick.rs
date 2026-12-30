//! Pick visual surfaces independently of the bullet/collision ray.
use crate::sim::maps::{DecalFace, DecalTarget, MapFile};
use bevy::prelude::*;
use serde_json::{Value, json};
use std::collections::HashMap;

use bevy::camera::primitives::{Aabb, MeshAabb};

#[derive(Component)]
pub(super) struct Imported(pub Option<usize>);

#[derive(Component)]
pub(super) struct Loaded;

#[derive(Component)]
pub(super) struct Receiver {
    pub model: Option<usize>,
    pub primitive: usize,
    pub source: Handle<Mesh>,
    pub two_sided: bool,
    pub object: Option<String>,
    pub(super) bounds: Option<Aabb>,
}

// Preserve the source before the terrain renderer partitions large meshes.
// Entity IDs and the number of GPU tiles differ between clients.
#[allow(clippy::too_many_arguments)]
pub(super) fn bind(
    ready: On<bevy::world_serialization::WorldInstanceReady>,
    roots: Query<(&Imported, Option<&super::mesh_edit::ImportedEdits>)>,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    names: Query<&Name>,
    parts: Query<(&Mesh3d, &MeshMaterial3d<StandardMaterial>)>,
    meshes: Res<Assets<Mesh>>,
    materials: Res<Assets<StandardMaterial>>,
    map: Res<super::Range>,
    mut commands: Commands,
) {
    let Ok((root, edits)) = roots.get(ready.entity) else {
        return;
    };
    commands.entity(ready.entity).insert(Loaded);
    for (primitive, entity) in children
        .iter_descendants(ready.entity)
        .filter(|e| parts.contains(*e))
        .enumerate()
    {
        let Ok((handle, material)) = parts.get(entity) else {
            continue;
        };
        let address = super::mesh_edit::MeshAddress::imported(root.0, primitive);
        if let Some(edit) = edits.and_then(|e| e.0.iter().find(|e| e.target == address.0)) {
            commands
                .entity(entity)
                .insert(super::mesh_edit::Pending(edit.clone()));
        }
        commands.entity(entity).insert(address);
        if root.0.is_some_and(|i| {
            map.5
                .models
                .get(i)
                .is_some_and(|m| !m.name.decal_receiver())
        }) {
            continue;
        }
        let Some(mat) = materials
            .get(&material.0)
            .filter(|m| m.alpha_mode == AlphaMode::Opaque)
        else {
            continue;
        };
        let Some(mesh) = meshes.get(&handle.0) else {
            continue;
        };
        if mesh.primitive_topology() != bevy::mesh::PrimitiveTopology::TriangleList {
            continue;
        }
        let mut object = None;
        let mut moving = false;
        for node in std::iter::once(entity)
            .chain(parents.iter_ancestors(entity))
            .take_while(|e| *e != ready.entity)
        {
            if let Ok(name) = names.get(node) {
                moving |= name.as_str() == "waterwheel";
                if root.0.is_none() && map.5.scene_objects.contains_key(name.as_str()) {
                    object = Some(name.to_string());
                }
            }
        }
        if !moving {
            commands.entity(entity).insert(Receiver {
                model: root.0,
                primitive,
                source: handle.0.clone(),
                two_sided: mat.cull_mode.is_none() || mat.double_sided,
                object,
                bounds: mesh.get_aabb(),
            });
        }
    }
}

#[derive(Component)]
pub(crate) struct DetailIndex(pub usize);

use crate::net::editing::inspection::surface_id as id;

use crate::net::editing::inspection::{bounds, mesh_target, triangle_hit};
fn triangles(
    mesh: &Mesh,
    eye: Vec3,
    dir: Vec3,
    mut best: f32,
    two_sided: bool,
) -> Option<(f32, Vec3)> {
    let pos = mesh.attribute(Mesh::ATTRIBUTE_POSITION)?.as_float3()?;
    let mut hit = None;
    let mut test = |a: usize, b: usize, c: usize| {
        let [a, b, c] = [a, b, c].map(|i| Vec3::from(pos[i]));
        if let Some((t, n)) = triangle_hit([a, b, c], eye, dir, best, two_sided) {
            hit = Some((t, n));
            best = t;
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
    imported: &Query<(&Receiver, &GlobalTransform)>,
    collision: Option<crate::sim::Hit>,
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
            let Some((distance, normal)) = triangles(mesh, local / size, ray / size, best, false)
            else {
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
    for (part, global) in imported {
        if part
            .object
            .as_ref()
            .is_some_and(|k| file.scene_objects.get(k).is_some_and(|o| o.removed))
        {
            continue;
        }
        let Some(mesh) = meshes.get(&part.source) else {
            continue;
        };
        let inv = global.affine().inverse();
        let local = inv.transform_point3(eye);
        let ray = inv.transform_vector3(dir);
        if let Some(bb) = part.bounds
            && bounds(
                local - Vec3::from(bb.center),
                ray,
                Vec3::from(bb.half_extents) + Vec3::splat(0.001),
                best,
            )
            .is_none()
        {
            continue;
        }
        if let Some((t, n)) = triangles(mesh, local, ray, best, part.two_sided) {
            best = t;
            let normal =
                Vec3::from(inv.matrix3.transpose() * bevy::math::Vec3A::from(n)).normalize();
            let point = eye + t * dir;
            let target = mesh_target(file, part.model, part.primitive, point, normal, collision);
            result = Some(
                json!({"target":target,"face":"front","offset":[0.,0.],"point":point,"normal":normal,"distance_m":t,"id":id(file,target)}),
            );
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn double_sided_decal_picks_the_visible_back_of_a_board() {
        let board = Mesh::from(Rectangle::default());
        assert!(triangles(&board, -Vec3::Z, Vec3::Z, 2., false).is_none());
        assert_eq!(
            triangles(&board, -Vec3::Z, Vec3::Z, 2., true),
            Some((1., -Vec3::Z))
        );
    }

    #[test]
    fn surface_pick_ignores_empty_cylinder_corners() {
        let mesh = Mesh::from(Cylinder::new(0.5, 1.));
        assert!(triangles(&mesh, Vec3::new(0.45, 2., 0.45), -Vec3::Y, 10., false).is_none());
        let (t, n) = triangles(&mesh, Vec3::Y * 2., -Vec3::Y, 10., false).unwrap();
        assert_eq!((t, n), (1.5, Vec3::Y));
    }
}
