//! Per-placement data for repeated map meshes. Each placement is still a
//! separate Mesh3d for visibility, shadows, sway and distance-based detail.
use crate::sim::maps::DecorationMaterial;
use bevy::{
    mesh::MeshTag,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::{render_resource::AsBindGroup, storage::ShaderBuffer},
    shader::ShaderRef,
};
use std::collections::{HashMap, HashSet};

const SHADER: Handle<Shader> = bevy::asset::uuid_handle!("3dfaff95-af31-4168-884d-8b63bbfe97d8");

#[derive(Asset, TypePath, AsBindGroup, Clone)]
#[bindless(index_table(range(50..51), binding(100)))]
pub(super) struct Placement {
    #[storage(50, read_only, binding_array(101))]
    pub(super) data: Handle<ShaderBuffer>,
    source: AssetId<StandardMaterial>,
}

impl MaterialExtension for Placement {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn deferred_vertex_shader() -> ShaderRef {
        SHADER.into()
    }
}

pub(super) type Instanced = ExtendedMaterial<StandardMaterial, Placement>;

pub(super) fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Instanced>::default())
        .add_systems(
            PostUpdate,
            sync_materials.before(bevy::asset::AssetEventSystems),
        );
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wesl(include_str!("instances.wesl"), "instances.wesl"),
        )
        .expect("static shader UUID");
}

/// The ordinary surface remains the owner of streaming, relief and foliage
/// settings. Only changes to those materials need to reach the instances.
#[derive(Component)]
pub(super) struct Source(pub Handle<StandardMaterial>);

pub(super) type Surface<'a> = AnyOf<(&'a MeshMaterial3d<StandardMaterial>, &'a Source)>;

pub(super) fn surface<'a>(
    (plain, instance): (
        Option<&'a MeshMaterial3d<StandardMaterial>>,
        Option<&'a Source>,
    ),
) -> &'a Handle<StandardMaterial> {
    plain
        .map(|m| &m.0)
        .or_else(|| instance.map(|m| &m.0))
        .expect("surface query")
}

fn sync_materials(
    mut events: MessageReader<AssetEvent<StandardMaterial>>,
    sources: Res<Assets<StandardMaterial>>,
    mut instances: ResMut<Assets<Instanced>>,
) {
    let changed: HashSet<_> = events
        .read()
        .filter_map(|event| match event {
            AssetEvent::Modified { id } | AssetEvent::Added { id } => Some(*id),
            _ => None,
        })
        .collect();
    if changed.is_empty() {
        return;
    }
    let dirty: Vec<_> = instances
        .iter()
        .filter(|(_, mat)| changed.contains(&mat.extension.source))
        .map(|(id, _)| id)
        .collect();
    for id in dirty {
        if let Some(mut mat) = instances.get_mut(id)
            && let Some(base) = sources.get(mat.extension.source)
        {
            mat.base.clone_from(base);
            mat.base.base_color = Color::WHITE;
        }
    }
}

/// Leave the standard PBR vertex colour path enabled. The shader substitutes
/// each placement's linear tint, so timber of different shades can batch.
pub(super) fn tinted(mut mesh: Mesh) -> Mesh {
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.; 4]; mesh.count_vertices()]);
    mesh
}

struct Group {
    finish: Option<DecorationMaterial>,
    entities: Vec<Entity>,
}

/// One immutable buffer per detail layer, released with its last material.
/// A mesh tag identifies a placement even as Bevy sorts, culls and batches it.
#[derive(Default)]
pub(super) struct Instances {
    data: Vec<Vec4>,
    groups: HashMap<Handle<StandardMaterial>, Group>,
}

impl Instances {
    /// Two extra records per spray of a shared bamboo variant.
    pub fn spray(&mut self, spine: Vec3, radial: Vec3, radius: f32) -> f32 {
        let index = self.data.len();
        self.data.push(spine.extend(0.));
        self.data.push(radial.extend(radius));
        index as f32
    }

    pub fn add_leaves(
        &mut self,
        entity: &mut EntityCommands,
        material: Handle<StandardMaterial>,
        value: Vec4,
        rgb: u32,
    ) {
        self.add(entity, material, value, None);
        self.data.push(Vec4::from_array(
            super::scene::color(rgb).to_linear().to_f32_array(),
        ));
    }

    /// Each tag points to the UV projection or plant dimensions, followed
    /// by the linear tint. Leaf cards multiply it by their vertex colours.
    pub fn add(
        &mut self,
        entity: &mut EntityCommands,
        material: Handle<StandardMaterial>,
        value: Vec4,
        finish: Option<&DecorationMaterial>,
    ) {
        let tag = MeshTag::new(self.data.len() as u32);
        self.data.push(value);
        if let Some(finish) = finish {
            let tint = super::scene::color(finish.color).to_linear();
            self.data.push(Vec4::new(
                tint.red,
                tint.green,
                tint.blue,
                finish.opacity.unwrap_or(1.),
            ));
        }
        let group = self.groups.entry(material).or_insert_with(|| Group {
            finish: finish.map(|m| DecorationMaterial {
                color: 0xffffff,
                ..m.clone()
            }),
            entities: Vec::new(),
        });
        group.entities.push(entity.id());
        entity.insert(tag);
    }

    pub fn finish(self, commands: &mut Commands, materials: &Assets<StandardMaterial>) {
        if self.groups.is_empty() {
            return;
        }
        let groups: Vec<_> = self
            .groups
            .into_iter()
            .map(|(source, group)| {
                let mut base = materials.get(&source).unwrap().clone();
                base.base_color = Color::WHITE;
                (source, base, group)
            })
            .collect();
        commands.queue(move |world: &mut World| {
            let buffer = world
                .resource_mut::<Assets<ShaderBuffer>>()
                .add(ShaderBuffer::from(self.data));
            let mut palette = Vec::new();
            for (source, base, group) in groups {
                // Parallax registration is complete. Keep distinct the world
                // periods of relief maps and any map-specific texture swaps.
                let relief = world
                    .get_resource::<super::parallax::Surfaces>()
                    .and_then(|s| s.0.get(&source.id()))
                    .copied();
                let key = (
                    group.finish,
                    base.base_color_texture.as_ref().map(Handle::id),
                    relief,
                );
                let (surface, material) =
                    if let Some((_, pair)) = palette.iter().find(|(k, _)| *k == key) {
                        pair
                    } else {
                        let material =
                            world
                                .resource_mut::<Assets<Instanced>>()
                                .add(ExtendedMaterial {
                                    base,
                                    extension: Placement {
                                        data: buffer.clone(),
                                        source: source.id(),
                                    },
                                });
                        palette.push((key, (source, material)));
                        &palette.last().unwrap().1
                    };
                for entity in group.entities {
                    world
                        .entity_mut(entity)
                        .insert((Source(surface.clone()), MeshMaterial3d(material.clone())));
                }
            }
        });
    }
}
