//! Shallow creek water for converted maps: the bed shows through where the
//! water is thin, the sky takes over at grazing angles, and ripples run with
//! the current.
use super::*;
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    platform::collections::HashMap,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};

const SHADER: Handle<Shader> = bevy::asset::uuid_handle!("8f3c2e61-5b7a-4d0e-9c41-2a6f1d3b7e95");

/// Material names that render as a creek.
const CREEK_MATERIALS: [&str; 1] = ["Country River"];

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub(super) struct Creek {
    /// x: how many metres of water hide the bed. yzw unused.
    #[uniform(100)]
    murk: Vec4,
}

impl Default for Creek {
    fn default() -> Self {
        Self {
            murk: vec4(0.35, 0., 0., 0.),
        }
    }
}

impl MaterialExtension for Creek {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

type Water = ExtendedMaterial<StandardMaterial, Creek>;

pub(super) fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Water>::default())
        .add_systems(PostUpdate, install);
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wesl(include_str!("creek.wesl"), "creek.wesl"),
        )
        .expect("static shader UUID");
}

fn install(
    mut commands: Commands,
    added: Query<
        (
            Entity,
            &bevy::gltf::GltfMaterialName,
            &MeshMaterial3d<StandardMaterial>,
        ),
        Added<MeshMaterial3d<StandardMaterial>>,
    >,
    materials: Res<Assets<StandardMaterial>>,
    mut water: ResMut<Assets<Water>>,
    mut made: Local<HashMap<AssetId<StandardMaterial>, Handle<Water>>>,
) {
    for (entity, name, material) in &added {
        if !CREEK_MATERIALS.contains(&name.0.as_str()) {
            continue;
        }
        let Some(base) = materials.get(&material.0) else {
            continue;
        };
        let handle = made
            .entry(material.0.id())
            .or_insert_with(|| {
                water.add(ExtendedMaterial {
                    base: base.clone(),
                    extension: Creek::default(),
                })
            })
            .clone();
        info!("creek water on {entity}");
        commands
            .entity(entity)
            .remove::<(super::scene::Flowing, MeshMaterial3d<StandardMaterial>)>()
            .insert(MeshMaterial3d(handle));
    }
}
