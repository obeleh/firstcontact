//! World-aligned support shared by a patch of jute and its backing. Only
//! the posed cloth samples the map. Vertices, including the torn edges,
//! use the same compact field in the colour, depth and motion passes.
use super::{CONTROLS, Capsule};
use bevy::prelude::*;

const SIDE: usize = 20;
pub(super) const FIELD: usize = 912;
const HEADER: usize = FIELD + SIDE * SIDE / 4;

pub(super) struct Ground {
    origin: Vec2,
    scale: f32,
    heights: [f32; SIDE * SIDE],
}

impl Ground {
    #[cfg(test)]
    pub(super) const fn level(y: f32) -> Self {
        Self {
            origin: Vec2::ZERO,
            scale: 1.,
            heights: [y; SIDE * SIDE],
        }
    }

    pub(super) fn sample(map: &crate::sim::Range, centre: Vec3, feet: f32, pitch: f32) -> Self {
        // Snapping keeps the interpolation fixed while the camera or the
        // soldier moves. Start below overhead cover, but above a riser.
        let tile = (centre.xz() / pitch).round() - (SIDE / 2) as f32;
        let origin = tile * pitch;
        let site = |i: usize| tile + vec2((i % SIDE) as f32, (i / SIDE) as f32);
        let sample = |cell: Vec2| {
            let at = cell * pitch;
            let top = vec3(at.x, feet + 0.65, at.y);
            map.ray(top, Vec3::NEG_Y, 2.15)
                .filter(|hit| hit.normal.y > 0.4)
                .map_or(feet - 1.5, |hit| hit.point.y)
        };
        let raw: [f32; SIDE * SIDE] = std::array::from_fn(|i| sample(site(i)));
        let mut heights = raw;
        // A bilinear ramp through a sharp riser cuts the upper tread.
        // Leave slopes planar. At a jump, probe the half-cell so the high
        // side extends at least half a cell past the lip: a short triangle
        // can straddle it even when its three vertices are clear.
        for z in 2..SIDE - 2 {
            for x in 2..SIDE - 2 {
                let i = z * SIDE + x;
                for j in [i - 1, i + 1, i - SIDE, i + SIDE] {
                    if raw[j] - raw[i] > pitch * 0.8 {
                        heights[i] = heights[i].max(raw[j]);
                        let across = sample(site(i).midpoint(site(j)));
                        if across - raw[i] > pitch * 0.4 {
                            let outside = 2 * i - j;
                            heights[outside] = heights[outside].max(across);
                        }
                    }
                }
            }
        }
        Self {
            origin,
            scale: pitch.recip(),
            heights,
        }
    }

    pub(super) fn height(&self, p: Vec3) -> f32 {
        let q =
            ((p.xz() - self.origin) * self.scale).clamp(Vec2::ZERO, Vec2::splat((SIDE - 1) as f32));
        let base = q.floor().min(Vec2::splat((SIDE - 2) as f32));
        let i = base.x as usize + base.y as usize * SIDE;
        let uv = q - base;
        let row = |j: usize| self.heights[j].lerp(self.heights[j + 1], uv.x);
        row(i).lerp(row(i + SIDE), uv.y)
    }

    // Last 112 vec4s of each 16 KiB binding. See ghillie.wesl.
    pub(super) fn write(
        &self,
        controls: &mut [Vec4; CONTROLS],
        guards: &[Capsule],
        shins: u32,
        receiver_right: Vec3,
    ) {
        for (slot, ys) in controls[FIELD..]
            .iter_mut()
            .zip(self.heights.chunks_exact(4))
        {
            *slot = Vec4::from_slice(ys);
        }
        // The hood uses one receiver plane instead of radial guards.
        // Leave the final slot for the rifle's right direction.
        debug_assert!(guards.len() <= 5);
        let radial = if receiver_right == Vec3::ZERO {
            guards.len()
        } else {
            0
        };
        controls[HEADER] = self.origin.extend(self.scale).extend(radial as f32);
        controls[CONTROLS - 1] = receiver_right.extend(if radial < guards.len() { 1. } else { 0. });
        for (i, (slot, c)) in controls[HEADER + 1..]
            .chunks_exact_mut(2)
            .zip(guards)
            .enumerate()
        {
            slot[0] = c.a.extend(c.radius + 0.004);
            let d = c.b - c.a;
            // Negative inverse length marks a shin that can catch the hem.
            let sign = if shins & (1 << i) != 0 { -1. } else { 1. };
            slot[1] = d.extend(sign / d.length_squared().max(1e-8));
        }
    }
}

#[cfg(test)]
mod ghillie_ground {
    use super::*;
    use crate::sim::Range;

    #[test]
    fn walking_the_grid_across_a_bank_preserves_its_support_plane() {
        let mut map = Range::default();
        map.block("bank", Vec3::ZERO, vec3(8., 0.2, 8.), 0);
        let angle = 0.20_f32;
        map.solids_mut()[0].pose.rotation = Quat::from_rotation_z(angle);
        for centre in [-0.08, 0., 0.15] {
            let field = Ground::sample(&map, Vec3::X * centre, 0., 0.07);
            for x in [-0.31, -0.02, 0.145, 0.4] {
                let height = field.height(vec3(x, 0., 0.015));
                let plane = angle.tan() * x + 0.1 / angle.cos();
                assert!((height - plane).abs() < 0.0001, "{height} vs {plane}");
            }
        }
    }

    #[test]
    fn strips_on_different_treads_clear_both_lips_without_lifting_the_low_end() {
        let mut map = Range::default();
        map.block("floor", vec3(0., -0.1, 0.), vec3(8., 0.2, 8.), 0);
        for (start, height) in [(-0.175, 0.12), (0.18, 0.27)] {
            map.block(
                "stone",
                vec3(start + 1., height * 0.5, 0.),
                vec3(2., height, 2.),
                0,
            );
        }
        let field = Ground::sample(&map, Vec3::ZERO, 0.12, 0.07);
        for (x, y) in [(-0.4, 0.), (-0.174, 0.12), (0., 0.12), (0.181, 0.27)] {
            assert!((field.height(Vec3::X * x) - y).abs() < 1e-5);
        }
    }
}
