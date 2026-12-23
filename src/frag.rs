//! Frag grenades and their explosions as the player sees them.
use bevy::prelude::*;

/// Grenades to draw this frame, and explosions not yet shown.
#[derive(Resource, Default)]
pub struct Grenades {
    pub live: Vec<Vec3>,
    pub blasts: Vec<Vec3>,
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
            Transform::from_translation(pos).with_scale(Vec3::splat(0.3)),
            PointLight {
                color: super::scene::color(0xffb060),
                intensity: FIRE_LUMENS,
                range: 18.,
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
            Transform::from_translation(pos + Vec3::Y * 0.3).with_scale(Vec3::splat(0.5)),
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
            pose.scale = Vec3::splat(0.5 + 2.5 * grow);
            pose.translation.y += 0.4 * dt;
        } else {
            pose.scale = Vec3::splat(0.3 + 2.2 * grow);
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
