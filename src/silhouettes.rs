//! Solid soldiers seen through walls, for the overlay of replays and demos.
//!
//! While [`Silhouettes`] names a soldier, every mesh of their model gets two
//! children with the same mesh, drawn in front of the world: one in their
//! colour and a slightly larger dark one behind it, which outlines them.
//! Only `watch::overlay` names any, and only while a recording plays. They
//! are gone again as soon as the overlay is off.
use super::*;
use bevy::camera::visibility::{NoFrustumCulling, VisibilitySystems};
use bevy::light::NotShadowCaster;
use bevy::mesh::{MeshVertexBufferLayoutRef, skinning::SkinnedMesh};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::render::render_resource::{
    AsBindGroup, CompareFunction, Face, RenderPipelineDescriptor, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use std::collections::HashMap;

const SHADER: Handle<Shader> = bevy::asset::uuid_handle!("714a95e1-f309-43c2-bf93-84d086b069aa");

/// The colour of each soldier to show, by id.
#[derive(Resource, Default)]
pub struct Silhouettes(pub HashMap<u64, Color>);

/// How far the outline stands out from the body, a metre away.
const OUTLINE: f32 = 0.0022;

#[derive(Asset, TypePath, AsBindGroup, Clone)]
#[bind_group_data(Outline)]
pub struct Flat {
    #[uniform(0)]
    color: LinearRgba,
    /// How far it stands out from the body, a metre away; 0 for the body.
    #[uniform(1)]
    grown: f32,
}

/// Whether a [`Flat`] is an outline.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Outline(bool);
impl From<&Flat> for Outline {
    fn from(flat: &Flat) -> Self {
        Self(flat.grown > 0.)
    }
}

impl Material for Flat {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    // Drawn after the opaque world.
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(depth) = &mut descriptor.depth_stencil {
            depth.depth_write_enabled = Some(true);
            depth.depth_compare = Some(CompareFunction::GreaterEqual);
        }
        // Only the far side of the larger shape shows, round the body.
        if key.bind_group_data.0 {
            descriptor.primitive.cull_mode = Some(Face::Front);
        }
        Ok(())
    }
}

/// A flat copy of the mesh it is a child of.
#[derive(Component)]
pub struct Copy;
/// A mesh that has its copies: the body and the outline.
#[derive(Component)]
pub struct Copied([Entity; 2]);

pub(super) fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Flat>::default())
        .init_resource::<Silhouettes>()
        // After the soldiers are posed and the overlay has chosen colours.
        .add_systems(
            PostUpdate,
            draw.before(VisibilitySystems::VisibilityPropagate)
                .before(TransformSystems::Propagate),
        );
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wesl(include_str!("silhouettes.wesl"), "silhouettes.wesl"),
        )
        .expect("static shader UUID");
}

type Source = (
    &'static Mesh3d,
    Option<&'static SkinnedMesh>,
    Option<&'static Copied>,
);

/// Gives the parts of every named soldier a copy, keeps its mesh and colour
/// up to date, and takes it away from everyone else.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw(
    mut commands: Commands,
    wanted: Res<Silhouettes>,
    soldiers: Query<(Entity, &kit::Remote)>,
    children: Query<&Children>,
    // Muzzle flashes and other effects cast no shadow and are not the body.
    parts: Query<Source, (Without<Copy>, Without<NotShadowCaster>)>,
    mut copies: Query<(&mut Mesh3d, &mut MeshMaterial3d<Flat>), With<Copy>>,
    mut flats: ResMut<Assets<Flat>>,
    mut made: Local<Vec<(Color, Handle<Flat>)>>,
    mut outline: Local<Option<Handle<Flat>>>,
    mut any: Local<bool>,
) {
    if wanted.0.is_empty() && !*any {
        return;
    }
    *any = !wanted.0.is_empty();
    let outline = outline.get_or_insert_with(|| {
        flats.add(Flat {
            color: LinearRgba::rgb(0.01, 0.01, 0.01),
            grown: OUTLINE,
        })
    });
    for (root, soldier) in &soldiers {
        let flat = wanted.0.get(&soldier.id()).map(|&color| {
            if let Some((_, flat)) = made.iter().find(|(c, _)| *c == color) {
                return flat.clone();
            }
            let flat = flats.add(Flat {
                color: color.to_linear() * 1.5,
                grown: 0.,
            });
            made.push((color, flat.clone()));
            flat
        });
        for part in children.iter_descendants(root) {
            let Ok((mesh, skin, copied)) = parts.get(part) else {
                continue;
            };
            match (&flat, copied) {
                (Some(flat), Some(copied)) => {
                    for (copy, look) in copied.0.into_iter().zip([flat, &*outline]) {
                        let Ok((mut shape, mut material)) = copies.get_mut(copy) else {
                            continue;
                        };
                        if shape.0 != mesh.0 {
                            shape.0 = mesh.0.clone();
                        }
                        if material.0 != *look {
                            material.0 = look.clone();
                        }
                    }
                }
                (Some(flat), None) => {
                    let pair = [flat, &*outline].map(|look| {
                        let mut copy = commands.spawn((
                            Copy,
                            mesh.clone(),
                            MeshMaterial3d(look.clone()),
                            Transform::default(),
                            Visibility::Inherited,
                            NotShadowCaster,
                            NoFrustumCulling,
                            ChildOf(part),
                        ));
                        if let Some(skin) = skin {
                            copy.insert(skin.clone());
                        }
                        copy.id()
                    });
                    commands.entity(part).insert(Copied(pair));
                }
                (None, Some(copied)) => {
                    for copy in copied.0 {
                        commands.entity(copy).despawn();
                    }
                    commands.entity(part).remove::<Copied>();
                }
                (None, None) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_named_soldiers_have_flat_copies_and_they_go_with_the_overlay() {
        let mut app = App::new();
        app.init_resource::<Silhouettes>()
            .init_resource::<Assets<Flat>>()
            .add_systems(Update, draw);
        let world = app.world_mut();
        let body = |id| kit::Remote::standing(id);
        let (a, b) = (world.spawn(body(1)).id(), world.spawn(body(2)).id());
        let limb = world.spawn((Mesh3d::default(), ChildOf(a))).id();
        let deep = world.spawn((Mesh3d::default(), ChildOf(limb))).id();
        world.spawn((Mesh3d::default(), NotShadowCaster, ChildOf(a)));
        world.spawn((Mesh3d::default(), ChildOf(b)));
        let mut count = |named: &[u64]| {
            app.world_mut().resource_mut::<Silhouettes>().0 =
                named.iter().map(|id| (*id, Color::WHITE)).collect();
            // Once more, so copies are neither copied nor added twice.
            app.update();
            app.update();
            let world = app.world_mut();
            let mut found: Vec<Entity> = world
                .query_filtered::<&ChildOf, With<Copy>>()
                .iter(world)
                .map(ChildOf::parent)
                .collect();
            found.sort();
            found
        };
        assert!(count(&[]).is_empty());
        // Each part has its body and its outline.
        let mut both = vec![limb, limb, deep, deep];
        both.sort();
        assert_eq!(count(&[1]), both, "the body without its flash");
        assert_eq!(count(&[1, 2]).len(), 6);
        assert_eq!(count(&[1]), both);
        assert!(count(&[]).is_empty());
        assert_eq!(count(&[1]), both, "and again");
    }
}
