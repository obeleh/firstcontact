//! Reflections from the sky and the nearest bank lights. No second camera.
use super::*;
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};

const SHADER: Handle<Shader> = bevy::asset::uuid_handle!("4e21db2a-c20c-4bd3-99ae-df5c5081793f");

#[derive(Asset, TypePath, AsBindGroup, Clone, Component)]
pub(super) struct Lagoon {
    #[uniform(100)]
    lamps: [Vec4; 8],
}

impl Lagoon {
    pub fn new(lights: &[crate::sim::maps::MapLight], center: Vec3) -> Self {
        let mut lamps = [Vec4::ZERO; 8];
        let mut bank: Vec<_> = lights.iter().filter(|l| l.intensity >= 400_000.).collect();
        bank.sort_by_key(|l| Vec3::from_array(l.pos).distance_squared(center).to_bits());
        for (slot, light) in lamps.iter_mut().zip(bank) {
            *slot = Vec3::from_array(light.pos).extend(light.intensity / 1_000_000.);
        }
        Self { lamps }
    }
}

impl MaterialExtension for Lagoon {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

type Water = ExtendedMaterial<StandardMaterial, Lagoon>;

pub(super) fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Water>::default())
        .add_systems(PostUpdate, install);
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wgsl(include_str!("lagoon.wgsl"), "lagoon.wgsl"),
        )
        .expect("static shader UUID");
}

fn install(
    mut commands: Commands,
    pending: Query<(Entity, &Lagoon, &MeshMaterial3d<StandardMaterial>)>,
    materials: Res<Assets<StandardMaterial>>,
    mut water: ResMut<Assets<Water>>,
) {
    for (entity, lagoon, material) in &pending {
        if let Some(base) = materials.get(&material.0) {
            let handle = water.add(ExtendedMaterial {
                base: base.clone(),
                extension: lagoon.clone(),
            });
            commands
                .entity(entity)
                .remove::<(Lagoon, MeshMaterial3d<StandardMaterial>)>()
                .insert(MeshMaterial3d(handle));
        }
    }
}
