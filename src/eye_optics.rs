//! Keep the scanned eyes and the face driver's pose. Only the material on
//! each eye primitive changes. Both eyes share a single light reflex.
use super::{atmosphere::Sky, skin};
use bevy::{
    mesh::{MeshTag, morph::MorphWeights},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use std::collections::HashMap;

const SHADER: Handle<Shader> = bevy::asset::uuid_handle!("a0f0a514-5c84-4fca-98c2-6cddcfa61aa6");

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Cornea {}

impl MaterialExtension for Cornea {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

type Optical = ExtendedMaterial<StandardMaterial, Cornea>;

pub(super) fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Optical>::default())
        .add_systems(PostUpdate, (fit, follow.after(TransformSystems::Propagate)));
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wesl(
                include_str!("../assets/shaders/eye_optics.wesl"),
                "eye_optics.wesl",
            ),
        )
        .expect("static shader UUID");
}

struct Lens {
    node: Entity,
    mesh: Entity,
    blink: usize,
}

#[derive(Component)]
struct Eyes {
    lenses: Vec<Lens>,
    pupil: Reflex,
}

// Face and Eye are tagged together in Update. Inspect their glTF scene
// in PostUpdate, after the first-person shadow materials have been installed.
#[allow(clippy::too_many_arguments)]
fn fit(
    mut commands: Commands,
    faces: Query<(Entity, &ChildOf), Added<skin::Face>>,
    children: Query<&Children>,
    eyes: Query<&Transform, With<skin::Eye>>,
    meshes: Query<&MeshMaterial3d<StandardMaterial>>,
    sources: Res<Assets<StandardMaterial>>,
    mut materials: ResMut<Assets<Optical>>,
    mut cache: Local<HashMap<AssetId<StandardMaterial>, Handle<Optical>>>,
) {
    for (face, parent) in &faces {
        let Ok(nodes) = children.get(parent.parent()) else {
            continue;
        };
        let mut lenses = Vec::new();
        for node in nodes.iter() {
            let (Ok(at), Ok(parts)) = (eyes.get(node), children.get(node)) else {
                continue;
            };
            let side = if at.translation.x > 0. {
                "eyeBlinkRight"
            } else {
                "eyeBlinkLeft"
            };
            let blink = skin::ARKIT.iter().position(|name| *name == side).unwrap();
            for mesh in parts.iter() {
                // The first-person shadow body has already lost its StandardMaterial.
                let Ok(source) = meshes.get(mesh) else {
                    continue;
                };
                let Some(base) = sources.get(&source.0) else {
                    continue;
                };
                let handle = cache.entry(source.id()).or_insert_with(|| {
                    materials.add(ExtendedMaterial {
                        base: StandardMaterial {
                            perceptual_roughness: 0.52,
                            reflectance: 0.20,
                            clearcoat: 0.82,
                            clearcoat_perceptual_roughness: 0.19,
                            ..base.clone()
                        },
                        extension: Cornea {},
                    })
                });
                commands
                    .entity(mesh)
                    .remove::<MeshMaterial3d<StandardMaterial>>()
                    .insert((
                        MeshMaterial3d(handle.clone()),
                        parameters(Quat::IDENTITY, 0., 0.36),
                    ));
                lenses.push(Lens { node, mesh, blink });
            }
        }
        if !lenses.is_empty() {
            commands.entity(face).insert(Eyes {
                lenses,
                pupil: default(),
            });
        }
    }
}

// Normalized dilation. Sample the light at 10 Hz and delay it by two
// samples. Constrict faster than we dilate. Initialize in the current light.
#[derive(Default)]
struct Reflex {
    until_sample: f32,
    history: Option<[f32; 2]>,
    target: f32,
    dilation: f32,
}

impl Reflex {
    fn step(&mut self, dt: f32, sample: impl FnOnce() -> f32) {
        self.until_sample -= dt;
        if self.until_sample <= 0. {
            self.until_sample = (self.until_sample + 0.1).max(0.);
            let next = sample();
            if let Some([old, recent]) = self.history {
                self.target = old;
                self.history = Some([recent, next]);
            } else {
                self.target = next;
                self.dilation = next;
                self.history = Some([next; 2]);
            }
        }
        let rate = if self.target < self.dilation { 5. } else { 2. };
        self.dilation += (self.target - self.dilation) * (1. - (-rate * dt).exp());
    }
}

fn dilation(ambient: f32, direct: f32) -> f32 {
    // The range's sky alone is 5300, full daylight adds about 62000.
    (1. - ((ambient + direct) / 65000.).sqrt()).clamp(0., 1.)
}

fn follow(
    time: Res<Time>,
    map: Res<crate::sim::Range>,
    sky: Res<Sky>,
    camera: Single<&GlobalTransform, With<Camera3d>>,
    mut faces: Query<(&mut Eyes, &MorphWeights)>,
    nodes: Query<(&Transform, &GlobalTransform)>,
    mut tags: Query<&mut MeshTag>,
) {
    let light = &sky.now;
    let sun = Vec3::from_array(light.sun_direction).normalize_or_zero();
    for (mut pair, weights) in &mut faces {
        let Eyes { lenses, pupil } = &mut *pair;
        let Ok((_, eye)) = nodes.get(lenses[0].node) else {
            continue;
        };
        let point = eye.translation();
        // Match the full-expression range. Sample the shared sun exposure
        // from one eye, including nearby cover in the collision map.
        if point.distance_squared(camera.translation()) > 15. * 15. {
            continue;
        }
        pupil.step(time.delta_secs(), || {
            let facing = eye.forward().dot(sun).max(0.);
            let direct = if facing > 0. && map.ray(point, sun, 40.).is_none() {
                light.sun_illuminance * facing
            } else {
                0.
            };
            dilation(light.ambient_brightness, direct)
        });
        let Some(first) = weights.weights().len().checked_sub(skin::ARKIT.len()) else {
            continue;
        };
        for lens in lenses {
            let (Ok((pose, _)), Ok(mut tag)) = (nodes.get(lens.node), tags.get_mut(lens.mesh))
            else {
                continue;
            };
            let blink = weights.weights()[first + lens.blink];
            tag.set_if_neq(parameters(pose.rotation, blink, pupil.dilation));
        }
    }
}

// One mesh tag instead of a material upload per moving eye. Match
// unpack4x8unorm in eye_optics.wesl, keeping zero rotation exact.
fn parameters(rotation: Quat, blink: f32, dilation: f32) -> MeshTag {
    let (yaw, pitch, _) = rotation.to_euler(EulerRot::YXZ);
    let angle = |a: f32| (128. + a * 160.).round() as u8;
    MeshTag::new(u32::from_le_bytes([
        angle(yaw),
        angle(pitch),
        (blink * 255.).round() as u8,
        (dilation * 255.).round() as u8,
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reflex_is_delayed_smooth_and_consistent_across_frame_rates() {
        let shade = dilation(5300., 0.);
        let sun = dilation(5300., 62000.);
        assert!(sun < dilation(5300., 22000.) && dilation(5300., 22000.) < shade);
        let sample = |fps| {
            let mut pupil = Reflex::default();
            pupil.step(0., || shade);
            let mut result = Vec::new();
            for frame in 1..=fps * 2 {
                let last = pupil.dilation;
                pupil.step(1. / fps as f32, || if frame <= fps { sun } else { shade });
                if frame <= fps / 5 {
                    assert_eq!(pupil.dilation, shade);
                }
                // The old light keeps driving the iris for two samples
                // after each change, plus up to one sampling interval.
                if frame <= fps + fps / 5 {
                    assert!((sun..=last).contains(&pupil.dilation));
                } else if frame * 10 > fps * 13 {
                    assert!((last..=shade).contains(&pupil.dilation));
                }
                if frame % (fps / 2) == 0 {
                    result.push(pupil.dilation);
                }
            }
            assert!(result[1] < 0.05 && result[3] > 0.5);
            // Slower recovery after the light goes away.
            assert!(shade - result[0] > result[2] - result[1]);
            result
        };
        for (slow, fast) in sample(30).into_iter().zip(sample(144)) {
            assert!((slow - fast).abs() < 0.04);
        }
    }
}
