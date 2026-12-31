//! Solid soldiers seen through walls, for the overlay of replays and demos.
//!
//! While [`Silhouettes`] names a soldier, every mesh of their model gets a
//! child with the same mesh in one flat colour, drawn in front of the world.
//! Only `watch::overlay` names any, and only while a recording plays. They
//! are gone again as soon as the overlay is off.
use super::*;
use bevy::camera::visibility::{NoFrustumCulling, VisibilitySystems};
use bevy::light::NotShadowCaster;
use bevy::mesh::{MeshVertexBufferLayoutRef, skinning::SkinnedMesh};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::render::render_resource::{
    AsBindGroup, CompareFunction, RenderPipelineDescriptor, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use std::collections::HashMap;

const SHADER: Handle<Shader> = bevy::asset::uuid_handle!("714a95e1-f309-43c2-bf93-84d086b069aa");

/// The colour of each soldier to show, by id.
#[derive(Resource, Default)]
pub struct Silhouettes(pub HashMap<u64, Color>);

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct Flat {
    #[uniform(0)]
    color: LinearRgba,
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
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(depth) = &mut descriptor.depth_stencil {
            depth.depth_write_enabled = Some(true);
            depth.depth_compare = Some(CompareFunction::GreaterEqual);
        }
        Ok(())
    }
}

/// A flat copy of the mesh it is a child of.
#[derive(Component)]
pub struct Copy;
/// A mesh that has its [`Copy`].
#[derive(Component)]
pub struct Copied(Entity);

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
    mut any: Local<bool>,
) {
    if wanted.0.is_empty() && !*any {
        return;
    }
    *any = !wanted.0.is_empty();
    for (root, soldier) in &soldiers {
        let flat = wanted.0.get(&soldier.id()).map(|&color| {
            if let Some((_, flat)) = made.iter().find(|(c, _)| *c == color) {
                return flat.clone();
            }
            let flat = flats.add(Flat {
                color: color.to_linear() * 1.5,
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
                    if let Ok((mut shape, mut material)) = copies.get_mut(copied.0) {
                        if shape.0 != mesh.0 {
                            shape.0 = mesh.0.clone();
                        }
                        if material.0 != *flat {
                            material.0 = flat.clone();
                        }
                    }
                }
                (Some(flat), None) => {
                    let mut copy = commands.spawn((
                        Copy,
                        mesh.clone(),
                        MeshMaterial3d(flat.clone()),
                        Transform::default(),
                        Visibility::Inherited,
                        NotShadowCaster,
                        NoFrustumCulling,
                        ChildOf(part),
                    ));
                    if let Some(skin) = skin {
                        copy.insert(skin.clone());
                    }
                    let copy = copy.id();
                    commands.entity(part).insert(Copied(copy));
                }
                (None, Some(copied)) => {
                    commands.entity(copied.0).despawn();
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
        let mut both = vec![limb, deep];
        both.sort();
        assert_eq!(count(&[1]), both, "the body without its flash");
        assert_eq!(count(&[1, 2]).len(), 3);
        assert_eq!(count(&[1]), both);
        assert!(count(&[]).is_empty());
        assert_eq!(count(&[1]), both, "and again");
    }
}
