//! Bake small, opaque trim into local building clusters. Keep colour in the
//! vertices so repeated paint colours do not need separate draw calls.
use super::{scene, wall_visibility::Cells};
use crate::sim::maps::{Decoration, Shape};
use bevy::prelude::*;
use std::collections::BTreeMap;

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Finish {
    Paint(u32),
    Surface(Handle<StandardMaterial>),
}

#[derive(Default)]
pub(super) struct Batches<'a> {
    bins: BTreeMap<([i32; 3], Finish, bool), Vec<&'a Decoration>>,
    curves: usize,
}

impl<'a> Batches<'a> {
    pub fn collect(&mut self, prop: &'a Decoration) -> bool {
        let m = &prop.material;
        if m.texture.is_some()
            || matches!(
                prop.shape,
                Shape::Culm
                    | Shape::Cone
                    | Shape::Wedge
                    | Shape::RoundedCylinder
                    | Shape::Half { .. }
            )
            || m.emissive.is_some()
            || m.opacity.unwrap_or(1.) != 1.
            || m.metallic != 0.
            || m.roughness < 0.6
            || Vec3::from_array(prop.size).length() > 3.
        {
            return false;
        }
        self.bin(prop, Finish::Paint(m.roughness.to_bits()))
    }

    // Keep the authored material (including its colour and UV transform).
    // Only the geometry is combined. Water needs its own animation state.
    pub fn surface(&mut self, prop: &'a Decoration, handle: &Handle<StandardMaterial>) -> bool {
        let m = &prop.material;
        prop.shape == Shape::Box
            && m.emissive.is_none()
            && m.opacity.unwrap_or(1.) == 1.
            && m.texture != Some(crate::sim::maps::Texture::Pool)
            && Vec3::from_array(prop.size).length() <= 3.
            && self.bin(prop, Finish::Surface(handle.clone()))
    }

    fn bin(&mut self, prop: &'a Decoration, finish: Finish) -> bool {
        let cell = (Vec3::from_array(prop.pos) / 3.)
            .floor()
            .as_ivec3()
            .to_array();
        // Keep the shared templates for excess curves on custom maps.
        if prop.shape != Shape::Box {
            if self.curves >= 1024 {
                return false;
            }
            self.curves += 1;
        }
        let mut sides = prop.size.map(f32::abs);
        sides.sort_by(f32::total_cmp);
        let fine_trim = matches!(finish, Finish::Paint(_)) && sides[1] < 0.06 && sides[2] < 0.5;
        self.bins
            .entry((cell, finish, fine_trim))
            .or_default()
            .push(prop);
        true
    }

    pub fn spawn(
        self,
        commands: &mut ChildSpawnerCommands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        cells: &mut Cells,
        embassy: bool,
    ) {
        let mut palette = BTreeMap::new();
        let cube = Mesh::from(Cuboid::default());
        let cylinders = [
            Mesh::from(Cylinder::new(0.5, 1.)),
            Cylinder::new(0.5, 1.).mesh().resolution(10).build(),
        ];
        let smooth = Sphere::new(0.5).mesh().uv(32, 20);
        let spheres = [
            Sphere::new(0.5).mesh().uv(14, 10),
            Sphere::new(0.5).mesh().uv(8, 6),
        ];
        for ((_, finish, fine_trim), parts) in self.bins {
            let material = match &finish {
                Finish::Surface(handle) => handle.clone(),
                Finish::Paint(rough) => palette
                    .entry(*rough)
                    .or_insert_with(|| {
                        materials.add(StandardMaterial {
                            perceptual_roughness: f32::from_bits(*rough),
                            ..default()
                        })
                    })
                    .clone(),
            };
            // Bound individual uploads even if many decorations share a cell.
            for cluster in parts.chunks(48) {
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = -lo;
                let mut diameter = 0f32;
                for p in cluster {
                    let center = Vec3::from_array(p.pos);
                    let size = Vec3::from_array(p.size);
                    let extent = Mat3::from_quat(Quat::from_array(p.rot)).abs() * size * 0.5;
                    lo = lo.min(center - extent);
                    hi = hi.max(center + extent);
                    if p.shape != Shape::Box {
                        diameter = diameter.max(size.max_element());
                    }
                }
                let center = (lo + hi) * 0.5;
                let radius = (hi - lo).length() * 0.5;
                let build = |level: usize| {
                    let mut merged: Option<Mesh> = None;
                    for p in cluster {
                        let tiled = p
                            .texture_repeats
                            .map(|r| scene::tiled_box(Vec3::from_array(r)));
                        let template = match p.shape {
                            Shape::Box => tiled.as_ref().unwrap_or(&cube),
                            Shape::Cylinder => &cylinders[level],
                            Shape::Sphere
                                if level == 0 && Vec3::from_array(p.size).max_element() >= 0.25 =>
                            {
                                &smooth
                            }
                            Shape::Sphere => &spheres[level],
                            Shape::Culm
                            | Shape::Cone
                            | Shape::Wedge
                            | Shape::RoundedCylinder
                            | Shape::Half { .. } => {
                                unreachable!("drawn separately")
                            }
                        };
                        let transform =
                            Transform::from_translation(Vec3::from_array(p.pos) - center)
                                .with_rotation(Quat::from_array(p.rot))
                                .with_scale(Vec3::from_array(p.size));
                        let mut mesh = template.clone().transformed_by(transform);
                        let rgb = match finish {
                            Finish::Paint(_) => scene::color(p.material.color).to_linear(),
                            Finish::Surface(_) => LinearRgba::WHITE,
                        };
                        let vertices = mesh
                            .attribute(Mesh::ATTRIBUTE_POSITION)
                            .unwrap()
                            .as_float3()
                            .unwrap();
                        let colors = mesh
                            .attribute(Mesh::ATTRIBUTE_NORMAL)
                            .unwrap()
                            .as_float3()
                            .unwrap()
                            .iter()
                            .zip(vertices)
                            .map(|(n, v)| {
                                // Static hemispheric ambient occlusion on undersides.
                                // Sunlight and actual shadow projection remain dynamic.
                                let light = if embassy {
                                    // Ground the plinths and shade the lower returns of
                                    // projecting trim. Keep the pattern fixed in world space.
                                    let point = center + Vec3::from_array(*v);
                                    let occlusion = 0.36 * (-point.y.max(0.) * 4.).exp();
                                    let grain = super::sky::fbm_3d(point * 2.7, 2) - 0.5;
                                    (0.91 + 0.27 * n[1].min(0.) + grain * 0.15) * (1. - occlusion)
                                } else {
                                    1. + 0.08 * n[1].min(0.)
                                };
                                [rgb.red * light, rgb.green * light, rgb.blue * light, 1.]
                            })
                            .collect::<Vec<_>>();
                        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
                        // Tiled parts carry tangents and plain ones do not;
                        // the batch gets its own below.
                        mesh.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
                        if let Some(batch) = &mut merged {
                            batch.merge(&mesh).expect("position, normal, UV and color");
                        } else {
                            merged = Some(mesh);
                        }
                    }
                    let mut batch = merged.unwrap();
                    // Normal and parallax maps on textured surfaces need them.
                    if matches!(finish, Finish::Surface(_)) {
                        batch
                            .generate_tangents()
                            .expect("batched boxes have positions, normals and UVs");
                    }
                    batch
                };
                let near = meshes.add(build(0));
                let mut entity = commands.spawn((
                    Mesh3d(near.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_translation(center),
                ));
                cells.add(&mut entity, center, radius);
                if fine_trim {
                    entity.insert(bevy::light::NotShadowCaster);
                }
                if diameter > 0. {
                    entity.insert(scene::MeshDetail {
                        near,
                        far: meshes.add(build(1)),
                        switch_distance: radius + 100. * diameter,
                    });
                }
            }
        }
    }
}

#[test]
fn trim_shares_geometry_across_colours_but_not_across_glass_or_cells() {
    let map = crate::sim::Level::Embassy.build();
    let mut trim = map
        .5
        .decorations
        .iter()
        .find(|p| p.shape == Shape::Box && Batches::default().collect(p))
        .unwrap()
        .clone();
    trim.pos = [0.5; 3];
    let mut other = trim.clone();
    other.material.color ^= 0xffffff;
    other.pos[0] += 1.;
    let mut glass = trim.clone();
    glass.material.opacity = Some(0.5);
    let mut next = trim.clone();
    next.pos[0] += 3.;
    let mut groups = Batches::default();
    assert!(groups.collect(&trim));
    assert!(groups.collect(&other));
    assert!(!groups.collect(&glass));
    assert_eq!(groups.bins.len(), 1);
    assert!(groups.collect(&next));
    assert_eq!(groups.bins.len(), 2);

    let handle = Handle::default();
    let mut surface = trim.clone();
    surface.material.texture = Some(crate::sim::maps::Texture::Pool);
    assert!(!groups.surface(&surface, &handle));
    assert!(!groups.surface(&glass, &handle));
    assert!(groups.surface(&trim, &handle));
    assert_eq!(groups.bins.len(), 3);
}
