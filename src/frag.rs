//! Frag grenades, their explosions and smoke clouds as the player sees them.
use crate::sim::{SMOKE_FLAT, Smoke};
use bevy::prelude::*;

/// Grenades to draw this frame, explosions not yet shown, and the smoke
/// clouds hanging in the air.
#[derive(Resource, Default)]
pub struct Grenades {
    pub live: Vec<Vec3>,
    pub blasts: Vec<Vec3>,
    pub smokes: Vec<Smoke>,
}

#[derive(Resource)]
pub struct Looks {
    body: Handle<Mesh>,
    paint: Handle<StandardMaterial>,
    ball: Handle<Mesh>,
}

#[derive(Component)]
pub struct Body;

/// A fireball or the smoke it leaves, `age` seconds after the blast.
#[derive(Component)]
pub struct Burst {
    age: f32,
    smoke: bool,
}

/// One billowing ball of a smoke cloud. Every puff of a cloud shares its
/// material, so the cloud fades as one.
#[derive(Component)]
pub struct Puff {
    /// The canister the cloud pours from; it identifies the cloud.
    cloud: Vec3,
    /// Place within the cloud, inside a unit sphere.
    offset: Vec3,
    size: f32,
}

/// Puffs per cloud. Enough overlap that a dense cloud is opaque.
const PUFFS: usize = 28;
const SMOKE_ALPHA: f32 = 0.55;
const FIRE_SECONDS: f32 = 0.35;
const SMOKE_SECONDS: f32 = 1.8;
const FIRE_LUMENS: f32 = 400_000.;

pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(Looks {
        body: meshes.add(Sphere::new(0.05)),
        paint: materials.add(StandardMaterial {
            base_color: Color::srgb(0.18, 0.21, 0.12),
            perceptual_roughness: 0.7,
            ..default()
        }),
        ball: meshes.add(Sphere::new(1.)),
    });
}

/// Spreads the puffs of a cloud through a unit sphere, denser near the
/// ground, the same way every time.
fn puff_layout() -> [(Vec3, f32); PUFFS] {
    std::array::from_fn(|i| {
        let golden = i as f32 * 2.399_963;
        let lift = (i as f32 + 0.5) / PUFFS as f32;
        let y = lift * 1.2 - 0.45;
        let reach = 0.7 * (1. - (y * 0.8).powi(2)).max(0.).sqrt();
        let offset = vec3(golden.cos() * reach, y, golden.sin() * reach);
        (offset, 0.42 + 0.1 * (golden * 1.7).sin())
    })
}

/// Keeps a set of puffs on every smoke cloud: grown and thinned with the
/// cloud, slowly turning, and gone with it.
pub fn smoke(
    mut commands: Commands,
    looks: Res<Looks>,
    grenades: Res<Grenades>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut puffs: Query<(
        Entity,
        &Puff,
        &mut Transform,
        &MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let mut drawn: Vec<Vec3> = vec![];
    for (entity, puff, mut pose, material) in &mut puffs {
        let Some(cloud) = grenades.smokes.iter().find(|s| s.pos == puff.cloud) else {
            commands.entity(entity).despawn();
            continue;
        };
        if !drawn.contains(&cloud.pos) {
            drawn.push(cloud.pos);
            if let Some(material) = materials.get_mut(&material.0) {
                material.base_color.set_alpha(SMOKE_ALPHA * cloud.density());
            }
        }
        let radius = cloud.radius();
        let turn = Quat::from_rotation_y(cloud.age * 0.06);
        let offset = turn * puff.offset * vec3(radius, radius * SMOKE_FLAT, radius);
        pose.translation = cloud.center() + offset;
        pose.scale = Vec3::splat(puff.size * radius) * vec3(1., 0.8, 1.);
    }
    for cloud in grenades.smokes.iter().filter(|s| !drawn.contains(&s.pos)) {
        // Double-sided, so a player inside the cloud is blinded too.
        let material = materials.add(StandardMaterial {
            base_color: Color::srgba(0.66, 0.66, 0.64, SMOKE_ALPHA * cloud.density()),
            alpha_mode: AlphaMode::Blend,
            // Lit puffs show banded outlines where they overlap.
            unlit: true,
            cull_mode: None,
            double_sided: true,
            ..default()
        });
        for (offset, size) in puff_layout() {
            commands.spawn((
                Puff {
                    cloud: cloud.pos,
                    offset,
                    size,
                },
                Mesh3d(looks.ball.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(cloud.center()).with_scale(Vec3::ZERO),
                // Puffs would shadow one another in hard-edged discs.
                bevy::light::NotShadowCaster,
                bevy::light::NotShadowReceiver,
            ));
        }
    }
}

pub fn update(
    mut commands: Commands,
    time: Res<Time>,
    looks: Res<Looks>,
    mut grenades: ResMut<Grenades>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut bodies: Query<(Entity, &mut Transform), (With<Body>, Without<Burst>)>,
    mut bursts: Query<(
        Entity,
        &mut Burst,
        &mut Transform,
        &MeshMaterial3d<StandardMaterial>,
        Option<&mut PointLight>,
    )>,
) {
    let mut live = grenades.live.iter();
    for (entity, mut pose) in &mut bodies {
        match live.next() {
            Some(&pos) => pose.translation = pos,
            None => commands.entity(entity).despawn(),
        }
    }
    for &pos in live {
        commands.spawn((
            Body,
            Mesh3d(looks.body.clone()),
            MeshMaterial3d(looks.paint.clone()),
            Transform::from_translation(pos),
        ));
    }
    for pos in grenades.blasts.drain(..) {
        let fire = materials.add(StandardMaterial {
            base_color: Color::srgba(1., 0.6, 0.2, 1.),
            emissive: LinearRgba::rgb(30., 12., 2.),
            alpha_mode: AlphaMode::Add,
            unlit: true,
            ..default()
        });
        commands.spawn((
            Burst {
                age: 0.,
                smoke: false,
            },
            Mesh3d(looks.ball.clone()),
            MeshMaterial3d(fire),
            Transform::from_translation(pos).with_scale(Vec3::splat(0.4)),
            PointLight {
                color: super::scene::color(0xffb060),
                intensity: FIRE_LUMENS,
                range: 26.,
                ..default()
            },
        ));
        let smoke = materials.add(StandardMaterial {
            base_color: Color::srgba(0.45, 0.43, 0.4, 0.55),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 1.,
            ..default()
        });
        commands.spawn((
            Burst {
                age: 0.,
                smoke: true,
            },
            Mesh3d(looks.ball.clone()),
            MeshMaterial3d(smoke),
            Transform::from_translation(pos + Vec3::Y * 0.3).with_scale(Vec3::splat(0.7)),
        ));
    }
    let dt = time.delta_secs();
    for (entity, mut burst, mut pose, material, light) in &mut bursts {
        burst.age += dt;
        let life = if burst.smoke {
            SMOKE_SECONDS
        } else {
            FIRE_SECONDS
        };
        let t = burst.age / life;
        if t >= 1. {
            commands.entity(entity).despawn();
            continue;
        }
        let grow = 1. - (1. - t) * (1. - t);
        let fade = (1. - t) * (1. - t);
        if burst.smoke {
            pose.scale = Vec3::splat(0.7 + 3.6 * grow);
            pose.translation.y += 0.4 * dt;
        } else {
            pose.scale = Vec3::splat(0.4 + 3.1 * grow);
        }
        if let Some(material) = materials.get_mut(&material.0) {
            if burst.smoke {
                material.base_color.set_alpha(0.55 * fade);
            } else {
                material.emissive = LinearRgba::rgb(30., 12., 2.) * fade;
            }
        }
        if let Some(mut light) = light {
            light.intensity = FIRE_LUMENS * fade;
        }
    }
}
