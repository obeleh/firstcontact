//! Glass shards thrown when a window pane breaks (#366).
//!
//! Each shard is a sliver of the pane's glass that flies out the way the
//! breaking shot or blast went, tumbles, lands on the floor below the
//! window and fades away.
use crate::sim::glass::Pane;
use bevy::prelude::*;

/// How long a shard lies on the floor before it is gone, in seconds.
const LIFETIME: f32 = 5.;
/// The last part of [`LIFETIME`], over which a shard shrinks away.
const FADE: f32 = 1.;
const GRAVITY: f32 = 9.81;
/// Shards a square metre of glass breaks into.
const PER_SQUARE_METRE: f32 = 26.;
const MOST: usize = 48;

#[derive(Component)]
pub struct Shard {
    velocity: Vec3,
    spin: Vec3,
    /// The floor height below the window, where the shard comes to rest.
    floor: f32,
    age: f32,
    size: Vec3,
}

/// A repeatable spread of values in [-1, 1] for shard `i` of a pane.
fn jitter(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9e37_79b9) ^ 0x85eb_ca6b;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    (x & 0xffff) as f32 / 32_767.5 - 1.
}

/// Where each shard of `pane` starts, how it moves, and its size, flying
/// towards `away`.
pub fn burst(pane: &Pane, away: Vec3) -> Vec<(Vec3, Vec3, Vec3)> {
    let area = pane.size.x * pane.size.y;
    let count = ((area * PER_SQUARE_METRE) as usize).clamp(8, MOST);
    let (right, up) = (pane.pose.rotation * Vec3::X, pane.pose.rotation * Vec3::Y);
    (0..count as u32)
        .map(|i| {
            let r = |k: u32| jitter(i * 7 + k + pane.solid as u32 * 131);
            let at = pane.pose.translation
                + right * r(0) * pane.size.x * 0.5
                + up * r(1) * pane.size.y * 0.5;
            let speed = 2.5 + 1.5 * r(2);
            let velocity = away * speed + right * r(3) * 1.2 + Vec3::Y * (0.6 + 0.8 * r(4));
            let size = vec3(0.03 + 0.03 * r(5).abs(), 0.04 + 0.05 * r(6).abs(), 0.004);
            (at, velocity, size)
        })
        .collect()
}

/// Throws the shards of `pane`, broken towards `away`, onto `floor`.
pub fn spawn(
    commands: &mut Commands,
    pane: &Pane,
    away: Vec3,
    floor: f32,
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
) {
    for (i, (at, velocity, size)) in burst(pane, away).into_iter().enumerate() {
        let spin = vec3(
            jitter(i as u32 * 3),
            jitter(i as u32 * 3 + 1),
            jitter(i as u32 * 3 + 2),
        ) * 14.;
        commands.spawn((
            Shard {
                velocity,
                spin,
                floor,
                age: 0.,
                size,
            },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(at)
                .with_rotation(pane.pose.rotation)
                .with_scale(size),
            bevy::light::NotShadowCaster,
        ));
    }
}

/// Moves every shard: it falls and tumbles until it lands, lies on the floor
/// and then shrinks away.
pub fn update(
    mut commands: Commands,
    time: Res<Time>,
    mut shards: Query<(Entity, &mut Shard, &mut Transform)>,
) {
    let dt = time.delta_secs().min(0.05);
    for (entity, mut shard, mut pose) in &mut shards {
        shard.age += dt;
        if shard.age >= LIFETIME {
            commands.entity(entity).despawn();
            continue;
        }
        let rest = shard.floor + shard.size.z;
        if pose.translation.y > rest {
            shard.velocity.y -= GRAVITY * dt;
            pose.translation += shard.velocity * dt;
            let spin = shard.spin * dt;
            pose.rotate(Quat::from_euler(EulerRot::XYZ, spin.x, spin.y, spin.z));
            if pose.translation.y <= rest {
                // It lands flat and stays.
                pose.translation.y = rest;
                let (yaw, _, _) = pose.rotation.to_euler(EulerRot::YXZ);
                pose.rotation = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-FRAC_PI_2);
            }
        }
        let left = (LIFETIME - shard.age) / FADE;
        pose.scale = shard.size * left.clamp(0., 1.);
    }
}

use std::f32::consts::FRAC_PI_2;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Range;
    use crate::sim::maps::WindowData;

    #[test]
    fn shards_leave_the_way_the_glass_broke_and_cover_the_pane() {
        let mut map = Range::default();
        map.add_window(&WindowData {
            pos: [0., 1.5, -3.],
            rot: [0., 0., 0., 1.],
            size: [1.2, 1.4, 0.02],
            color: 0,
            health: 1,
            retention: 0.9,
        });
        let pane = &map.panes()[0];
        let shards = burst(pane, Vec3::NEG_Z);
        assert!(shards.len() >= 20, "{}", shards.len());
        for &(at, velocity, _) in &shards {
            assert!(velocity.z < -0.5, "{velocity}");
            assert!((at.x.abs() <= 0.6) && (at.y - 1.5).abs() <= 0.7, "{at}");
        }
        // They spread over the pane rather than leaving one point.
        let left = shards.iter().filter(|s| s.0.x < 0.).count();
        assert!(left > shards.len() / 4 && left < shards.len() * 3 / 4);
        assert_eq!(burst(pane, Vec3::NEG_Z), shards, "the same every time");
    }
}
