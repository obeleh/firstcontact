//! Directional ambient light and reflections for the kit under the player's
//! camera. Direct light, shadows, fog and exposure still use Bevy's PBR path.
use super::*;
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    render::{
        render_resource::{AsBindGroup, Buffer, ShaderType, StorageBuffer},
        renderer::{RenderDevice, RenderQueue},
    },
    shader::ShaderRef,
};
use std::collections::HashMap;

#[derive(Component)]
pub(super) struct ViewSurface {
    pub weapon: bool,
}

const SHADER: Handle<Shader> = bevy::asset::uuid_handle!("e1a70d42-dfa8-4525-ae29-c45be59cb100");

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Finish {
    #[texture(100)]
    #[sampler(101)]
    sky: Handle<Image>,
    #[storage(102, read_only, buffer)]
    light: Buffer,
    #[uniform(103)]
    hand_shadow: f32,
}

impl MaterialExtension for Finish {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

type ViewMaterial = ExtendedMaterial<StandardMaterial, Finish>;

/// One small buffer shared by all finishes. Directions are in world space
/// (+X, -X, +Y, -Y, +Z, -Z), as are the two glove contact points.
#[derive(ShaderType, Default)]
struct Surroundings {
    faces: [Vec4; 6],
    thumb: Vec3,
    palm: Vec3,
}

#[derive(Resource, Default)]
struct Probe {
    buffer: StorageBuffer<Surroundings>,
    target: [Vec4; 6],
    next_sample: f32,
}

pub(super) fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<ViewMaterial>::default())
        .init_resource::<Probe>()
        .add_systems(
            PostUpdate,
            (sample_light, apply_finish)
                .chain()
                .after(TransformSystems::Propagate),
        );
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wgsl(include_str!("view_finish.wgsl"), "view_finish.wgsl"),
        )
        .expect("static shader UUID");
}

/// RGB is the local bounce colour. Alpha is the portion of the sky
/// visible in that direction. Reuse the map's spatial index, including
/// the terrain and collision mesh of imported maps.
fn surroundings(map: &Range, eye: Vec3) -> [Vec4; 6] {
    [
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ]
    .map(|axis| {
        let (u, v) = axis.any_orthonormal_pair();
        let mut light = Vec4::ZERO;
        for offset in [Vec3::ZERO, u, -u, v, -v] {
            let dir = (axis + offset * 0.65).normalize();
            light += if let Some(hit) = map.ray(eye, dir, 14.) {
                let rgb = map.0.get(hit.surface).map_or(0x736750, |s| s.color);
                let tint = scene::color(rgb).to_linear().to_vec3();
                (Vec3::splat(0.13) + tint * 0.8).extend(0.)
            } else if dir.y < -0.1 {
                vec4(0.25, 0.22, 0.18, 0.)
            } else {
                vec4(0.90, 0.96, 1., 1.)
            };
        }
        light / 5.
    })
}

fn sample_light(
    map: Res<Range>,
    time: Res<Time>,
    camera: Single<&GlobalTransform, With<Camera3d>>,
    parts: Query<(&kit::ViewPart, &GlobalTransform)>,
    mut probe: ResMut<Probe>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let probe = &mut *probe;
    // The light field varies much more slowly than the rifle. Only the
    // reflection direction and hand pose have to track every rendered frame.
    if time.elapsed_secs() >= probe.next_sample {
        probe.target = surroundings(&map, camera.translation());
        probe.next_sample = time.elapsed_secs() + 0.10;
    }
    let blend = if probe.buffer.buffer().is_none() {
        1.
    } else {
        1. - (-time.delta_secs() * 10.).exp()
    };
    let light = probe.buffer.get_mut();
    for (face, target) in light.faces.iter_mut().zip(probe.target) {
        *face = face.lerp(target, blend);
    }
    if let Some((_, hand)) = parts
        .iter()
        .find(|(part, _)| matches!(part, kit::ViewPart::Hand))
    {
        light.thumb = hand.transform_point(vec3(-0.044, 0.026, -0.035));
        light.palm = hand.transform_point(vec3(-0.025, -0.032, 0.));
    }
    probe.buffer.write_buffer(&device, &queue);
}

type MaterialCache = HashMap<(AssetId<StandardMaterial>, bool), Handle<ViewMaterial>>;

/// Upgrade the local instance only. Remote soldiers can share the original
/// glTF materials without picking up light sampled at the player's camera.
fn apply_finish(
    mut commands: Commands,
    sky: Res<scene::SkyTexture>,
    probe: Res<Probe>,
    surfaces: Query<(Entity, &ViewSurface, &MeshMaterial3d<StandardMaterial>)>,
    originals: Res<Assets<StandardMaterial>>,
    mut materials: ResMut<Assets<ViewMaterial>>,
    mut cache: Local<MaterialCache>,
) {
    let Some(buffer) = probe.buffer.buffer() else {
        return;
    };
    if sky.is_changed() {
        for (_, material) in materials.iter_mut() {
            material.extension.sky = sky.active.clone();
        }
    }
    for (entity, surface, original) in &surfaces {
        let Some(base) = originals.get(&original.0) else {
            continue;
        };
        if base.unlit {
            // Muzzle flash cards are also descendants of the rifle.
            commands.entity(entity).remove::<ViewSurface>();
            continue;
        }
        let material = cache
            .entry((original.id(), surface.weapon))
            .or_insert_with(|| {
                materials.add(ExtendedMaterial {
                    base: base.clone(),
                    extension: Finish {
                        sky: sky.active.clone(),
                        light: buffer.clone(),
                        hand_shadow: if surface.weapon { 1. } else { 0. },
                    },
                })
            });
        commands
            .entity(entity)
            .remove::<(ViewSurface, MeshMaterial3d<StandardMaterial>)>()
            .insert(MeshMaterial3d(material.clone()));
    }
}

#[test]
fn a_nearby_wall_replaces_the_sky_only_on_its_side() {
    let mut map = Range::layout();
    let eye = vec3(0., 100., 0.);
    let open = surroundings(&map, eye);
    map.block("wall", eye + Vec3::X * 2., vec3(0.2, 4., 4.), 0xb54b31);
    let sheltered = surroundings(&map, eye);
    assert!(open[0].w > 0.5);
    assert_eq!(sheltered[0].w, 0.);
    assert!(sheltered[0].x > sheltered[0].z);
    assert_eq!(sheltered[1..], open[1..]);
    assert_eq!(sheltered[2].w, 1.);
    assert_eq!(sheltered[3].w, 0.);
}
