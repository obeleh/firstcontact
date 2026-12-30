//! Map-authored layers on top of the existing forward PBR material.
use super::instances::Source;
use crate::sim::maps::TextureVariation;
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};
use std::collections::HashMap;

const SHADER: Handle<Shader> = bevy::asset::uuid_handle!("c08346ac-972d-459b-8879-f1f717db8b5a");

#[derive(Clone, ShaderType)]
struct Settings {
    controls: Vec4,
    scales: Vec4,
    brick: Vec4,
    misc: Vec4,
}

impl Settings {
    fn material(&self, source: &StandardMaterial) -> StandardMaterial {
        let mut base = source.clone();
        let wang = self.controls.w > 0.;
        base.stochastic_tiling = !wang
            && self.brick.x == 0.
            && (base.stochastic_tiling || self.controls.y > 0.)
            && std::env::var("FC_ANTI_TILING").as_deref() != Ok("0");
        // Projected colour no longer follows the mesh's tangent frame.
        // Never light it with unprojected bumps or displace only one layer.
        if wang || self.controls.z > 0. {
            base.normal_map_texture = None;
            base.depth_map = None;
        }
        base
    }
}

impl From<&TextureVariation> for Settings {
    fn from(v: &TextureVariation) -> Self {
        Self {
            controls: vec4(
                v.seed as f32,
                u8::from(v.stochastic) as f32,
                v.triplanar_scale,
                u8::from(v.wang) as f32,
            ),
            scales: vec4(
                v.macro_scale,
                v.macro_strength,
                v.detail_scale,
                v.detail_strength,
            ),
            brick: vec4(
                v.bricks[0] as f32,
                v.bricks[1] as f32,
                v.brick_color,
                v.brick_roughness,
            ),
            misc: vec4(v.brick_offset, 0., 0., 0.),
        }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub(super) struct Variation {
    #[uniform(100)]
    settings: Settings,
    source: AssetId<StandardMaterial>,
}

impl MaterialExtension for Variation {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

pub(super) type Varied = ExtendedMaterial<StandardMaterial, Variation>;

pub(super) fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Varied>::default())
        .add_systems(PostUpdate, sync.before(bevy::asset::AssetEventSystems));
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wesl(include_str!("variation.wesl"), "variation.wesl"),
        )
        .expect("static shader UUID");
}

// Keep the source handle alive for texture streaming and graphics preset changes.
fn sync(
    mut events: MessageReader<AssetEvent<StandardMaterial>>,
    sources: Res<Assets<StandardMaterial>>,
    mut varied: ResMut<Assets<Varied>>,
) {
    if varied.is_empty() {
        events.clear();
        return;
    }
    let changes: std::collections::HashSet<_> = events
        .read()
        .filter_map(|event| match event {
            AssetEvent::Modified { id } => Some(*id),
            _ => None,
        })
        .collect();
    if changes.is_empty() {
        return;
    }
    let dirty: Vec<_> = varied
        .iter()
        .filter(|(_, mat)| changes.contains(&mat.extension.source))
        .map(|(id, _)| id)
        .collect();
    for id in dirty {
        let mut mat = varied.get_mut(id).unwrap();
        if let Some(base) = sources.get(mat.extension.source) {
            mat.base = mat.extension.settings.material(base);
        }
    }
}

/// Share one extension per finish, even on maps with thousands of placements.
#[derive(Default)]
pub(super) struct Palette(HashMap<Handle<StandardMaterial>, (Settings, Vec<Entity>)>);

impl Palette {
    pub fn add(
        &mut self,
        entity: Entity,
        source: Handle<StandardMaterial>,
        rule: &TextureVariation,
    ) {
        self.0
            .entry(source)
            .or_insert_with(|| (rule.into(), Vec::new()))
            .1
            .push(entity);
    }

    pub fn finish(self, commands: &mut Commands, materials: &Assets<StandardMaterial>) {
        if self.0.is_empty() {
            return;
        }
        let groups: Vec<_> = self
            .0
            .into_iter()
            .map(|(source, (settings, entities))| {
                let base = settings.material(materials.get(&source).unwrap());
                (source, settings, entities, base)
            })
            .collect();
        commands.queue(move |world: &mut World| {
            for (source, settings, entities, base) in groups {
                let handle = world
                    .resource_mut::<Assets<Varied>>()
                    .add(ExtendedMaterial {
                        base,
                        extension: Variation {
                            settings,
                            source: source.id(),
                        },
                    });
                for entity in entities {
                    world
                        .entity_mut(entity)
                        .remove::<MeshMaterial3d<StandardMaterial>>()
                        .insert((Source(source.clone()), MeshMaterial3d(handle.clone())));
                }
            }
        });
    }
}
