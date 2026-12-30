//! The geranium beds on Waldau. The long edge of each old flower panel
//! gives the width of the bed. The stems, leaves and flowers grow in depth
//! in proportion to their height, even on a narrow windowsill.
use super::*;
use crate::sim::maps::Decoration;
use bevy::mesh::{Indices, PrimitiveTopology};

pub(super) fn pose(prop: &Decoration) -> Transform {
    let [x, h, z] = prop.size;
    let across = if z > x {
        std::f32::consts::FRAC_PI_2
    } else {
        0.
    };
    Transform::from_translation(Vec3::from_array(prop.pos))
        .with_rotation(Quat::from_array(prop.rot) * Quat::from_rotation_y(across))
        .with_scale(vec3(x.max(z) / 1.8, h, h))
}

#[derive(Default)]
struct Bed {
    points: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Bed {
    fn vertex(&mut self, p: Vec3, color: Vec3) -> u32 {
        self.points.push(p.to_array());
        self.colors.push(color.extend(1.).to_array());
        (self.points.len() - 1) as u32
    }

    fn stalk(&mut self, root: Vec3, tip: Vec3) {
        let start = self.points.len() as u32;
        for i in 0..4 {
            let d = Quat::from_rotation_y(i as f32 * std::f32::consts::FRAC_PI_2) * Vec3::X;
            self.vertex(root + d * 0.011, vec3(0.026, 0.05, 0.008));
            self.vertex(tip + d * 0.006, vec3(0.08, 0.16, 0.02));
            let a = start + i * 2;
            let b = start + (i + 1) % 4 * 2;
            self.indices.extend([a, b, a + 1, b, b + 1, a + 1]);
        }
    }

    // A rounded leaf with a darker band inside the scalloped edge.
    // The stalk touches the centre, where the veins fan out.
    fn leaf(&mut self, attach: Vec3, out: Vec3, radius: f32, green: Vec3, near: bool) {
        let normal = (Vec3::Y + out * 0.8).normalize();
        let right = Vec3::Y.cross(out);
        let forward = normal.cross(right);
        let centre = attach + forward * radius * 0.48;
        let hub = self.vertex(centre, green * 1.28);
        let steps = if near { 21 } else { 7 };
        for i in 0..steps {
            let (s, c) = (std::f32::consts::TAU * i as f32 / steps as f32).sin_cos();
            let d = right * c + forward * s;
            let vein = if i % 3 == 0 { 0. } else { 1. };
            let edge = d * (0.90 + 0.10 * vein) + normal * (0.08 * vein - 0.13 * c * c);
            let a = self.vertex(centre + edge * radius, green * (0.85 + 0.23 * vein));
            if near {
                let b = hub + 1 + (i + 1) % steps * 2;
                self.vertex(
                    centre + (d * 0.64 + normal * (0.05 + 0.07 * vein)) * radius,
                    green * (0.93 - 0.49 * vein),
                );
                self.indices
                    .extend([hub, a + 1, b + 1, a + 1, a, b, a + 1, b, b + 1]);
            } else {
                self.indices.extend([hub, a, hub + 1 + (i + 1) % steps]);
            }
        }
    }

    fn floret(&mut self, centre: Vec3, normal: Vec3, red: Vec3, near: bool) {
        let right = normal.any_orthonormal_vector();
        let up = normal.cross(right);
        let hub = self.vertex(centre, vec3(0.35, 0.045, 0.016));
        let steps = if near { 15 } else { 6 };
        for i in 0..steps {
            let (s, c) = (std::f32::consts::TAU * i as f32 / steps as f32).sin_cos();
            let rim = if i % 3 == 0 { 0.63 } else { 1. };
            let edge = (right * c + up * s) * rim + normal * (0.46 * rim + 0.13 * c);
            let a = self.vertex(centre + edge * if near { 0.045 } else { 0.077 }, red * rim);
            self.indices.extend([hub, a, hub + 1 + (i + 1) % steps]);
        }
    }
}

/// Keep the same fourteen flower heads in both meshes. Distant beds
/// have fewer leaf lobes and larger, simpler florets.
pub(super) fn mesh(near: bool) -> Mesh {
    let mut bed = Bed::default();
    for i in 0..14 {
        let angle = i as f32 * 2.4;
        let root = vec3((i as f32 - 6.5) * 0.112, -0.515, angle.cos() * 0.09);
        let tip = root
            + vec3(
                0.046 * angle.sin(),
                0.70 + 0.16 * (angle * 1.5).cos(),
                0.085 * angle.cos(),
            );
        bed.stalk(root, tip);
        for j in 0..8 {
            if !near && j % 2 == 1 {
                continue;
            }
            let t = j as f32 / 8.;
            let out = Quat::from_rotation_y(angle + 2.4 * j as f32) * Vec3::X;
            let green = vec3(0.052, 0.115, 0.018) * (0.65 + 0.65 * t + 0.32 * out.x);
            bed.leaf(
                root.lerp(tip, 0.12 + t * 0.68),
                out,
                0.148 - 0.034 * t + 0.015 * out.z,
                green,
                near,
            );
        }
        let count = if near { 13 } else { 5 };
        for j in 0..count {
            let lift = j as f32 / (count - 1) as f32;
            let out = Quat::from_rotation_y(angle + 2.4 * j as f32) * Vec3::X;
            let n = out * (1. - lift * lift).sqrt() + Vec3::Y * lift;
            let red = vec3(0.53 + 0.26 * out.x, 0.013 + 0.01 * lift, 0.024);
            bed.floret(tip + n * 0.042, n, red, near);
        }
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, bed.points)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, bed.colors)
        .with_inserted_indices(Indices::U32(bed.indices));
    mesh.compute_smooth_normals();
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    fn extent_and_triangles(mesh: &Mesh) -> (Vec3, usize) {
        let Some(VertexAttributeValues::Float32x3(points)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("geranium positions");
        };
        let (lo, hi) = points.iter().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(lo, hi), p| (lo.min(Vec3::from(*p)), hi.max(Vec3::from(*p))),
        );
        let triangles = mesh.indices().map_or(points.len(), |i| i.len()) / 3;
        (hi - lo, triangles)
    }

    // #944: the bed plants must be solid clumps, never flat cards. Each
    // level of detail is a row of plants as deep as half its height or more,
    // and the distant one stays lighter than the near one.
    #[test]
    fn geraniums_are_solid_clumps_at_both_levels_of_detail() {
        let (near, near_tris) = extent_and_triangles(&mesh(true));
        let (far, far_tris) = extent_and_triangles(&mesh(false));
        for size in [near, far] {
            assert!(size.min_element() > 0.5 * size.y, "a flat plant: {size}");
        }
        assert!(far_tris < near_tris, "{far_tris} >= {near_tris}");
    }
}
