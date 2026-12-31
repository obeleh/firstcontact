//! Pick addressed artwork independently of collision. Preserve overlapping
//! instances as separate choices, but report only the nearest face of each.
use super::super::super::bamboo::Culm;
use super::{Addressed, source};
use crate::net::editing::inspection::{bounds, triangle_hit};
use crate::sim::maps::{MapFile, Shape};
use bevy::{
    camera::primitives::MeshAabb,
    mesh::{PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use serde_json::{Value, json};
use std::collections::HashMap;

struct Face {
    t: f32,
    normal: Vec3,
    triangle: usize,
    vertices: [usize; 3],
}

fn nearest(mesh: &Mesh, eye: Vec3, dir: Vec3, plant: Option<Culm>, leaves: bool) -> Option<Face> {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return None;
    }
    let pos = mesh
        .try_attribute(Mesh::ATTRIBUTE_POSITION)
        .ok()?
        .as_float3()?;
    // Follow the vertex shader on the CPU only for candidate instances.
    // The second UV set records stalk centres or two-record twig addresses.
    let mut placed = Vec::new();
    if let Some(plant) = plant {
        let VertexAttributeValues::Float32x2(uv) = mesh.attribute(Mesh::ATTRIBUTE_UV_1)? else {
            return None;
        };
        let scale = plant.placement();
        if leaves {
            let first = uv.first()?[0] as usize;
            let roots = plant.spray_roots();
            for (&p, anchor) in pos.iter().zip(uv) {
                let j = (anchor[0] as usize).checked_sub(first)? / 2;
                let &(root, moved) = roots.get(j)?;
                placed.push((moved + (Vec3::from(p) - root) * scale.w).to_array());
            }
        } else {
            for (&p, &[x, y]) in pos.iter().zip(uv) {
                let spine = vec3(x, y, 0.);
                placed.push((spine * scale.x + (Vec3::from(p) - spine) * scale.y).to_array());
            }
        }
    }
    let pos = if plant.is_some() {
        placed.as_slice()
    } else {
        pos
    };
    let mut hit = None;
    let mut limit = 250.;
    let mut test = |triangle, vertices: [usize; 3]| {
        if vertices.iter().any(|&i| i >= pos.len()) {
            return;
        }
        let points = vertices.map(|i| Vec3::from(pos[i]));
        if let Some((t, normal)) = triangle_hit(points, eye, dir, limit, true) {
            limit = t;
            hit = Some(Face {
                t,
                normal,
                triangle,
                vertices,
            });
        }
    };
    if let Some(indices) = mesh.indices() {
        let mut it = indices.iter();
        for triangle in 0..indices.len() / 3 {
            test(triangle, [it.next()?, it.next()?, it.next()?]);
        }
    } else {
        for triangle in 0..pos.len() / 3 {
            let i = triangle * 3;
            test(triangle, [i, i + 1, i + 2]);
        }
    }
    hit
}

pub(super) fn hits(
    file: &MapFile,
    eye: Vec3,
    dir: Vec3,
    meshes: &Assets<Mesh>,
    parts: &Addressed,
) -> Vec<Value> {
    let mut found = Vec::new();
    let mut boxes = HashMap::new();
    for (address, tile, current, receiver, lod, global) in parts {
        let target = &address.0;
        if receiver
            .and_then(|r| r.object.as_ref())
            .is_some_and(|id| file.scene_objects.get(id).is_some_and(|o| o.removed))
        {
            continue;
        }
        let plant = if target.kind == "detail" {
            let Some(d) = file.decorations.get(target.index) else {
                continue;
            };
            if file.design.removed.decorations.contains(&target.index) {
                continue;
            }
            (d.shape == Shape::Culm).then(|| Culm::new(d))
        } else {
            None
        };
        let handle = source(current, tile, receiver, lod);
        let Some(mesh) = meshes.get(handle) else {
            continue;
        };
        let inv = global.affine().inverse();
        let local = inv.transform_point3(eye);
        let ray = inv.transform_vector3(dir);
        if !ray.is_finite() || !local.is_finite() {
            continue;
        }
        let leaves = target.primitive == 1;
        let bb = if let Some(c) = plant {
            if file
                .design
                .mesh_edits
                .iter()
                .any(|e| &e.target == target && !e.positions.is_empty())
            {
                None
            } else if leaves {
                Some(c.leaf_bounds())
            } else {
                Some(c.stalk_bounds())
            }
        } else {
            *boxes.entry(handle.id()).or_insert_with(|| mesh.get_aabb())
        };
        if let Some(bb) = bb
            && bounds(
                local - Vec3::from(bb.center),
                ray,
                Vec3::from(bb.half_extents) + Vec3::splat(0.001),
                250.,
            )
            .is_none()
        {
            continue;
        }
        if let Some(face) = nearest(mesh, local, ray, plant, leaves) {
            let normal = Vec3::from(inv.matrix3.transpose() * bevy::math::Vec3A::from(face.normal))
                .normalize();
            found.push((target, face, normal));
        }
    }
    found.sort_by(|a, b| a.1.t.total_cmp(&b.1.t).then_with(|| a.0.cmp(b.0)));
    found
        .into_iter()
        .take(32)
        .map(|(target, face, normal)| {
            let mut capabilities = vec!["mesh"];
            if target.kind == "detail"
                && file
                    .decorations
                    .get(target.index)
                    .is_some_and(crate::net::editing::static_detail)
            {
                capabilities.push("modify");
            }
            json!({
                "id":format!("{}-{}",target.kind,target.index),
                "target_id":format!("{}-{}:{}",target.kind,target.index,target.primitive),
                "capabilities":capabilities,
                "target":target,"distance_m":face.t,"point":eye+face.t*dir,"normal":normal,
                "triangle":face.triangle,"vertices":face.vertices
            })
        })
        .collect()
}
