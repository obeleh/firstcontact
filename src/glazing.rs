//! Window panes shade with their own surface. Clear glass is not in the depth
//! and normal prepass, so by default a pane would take its normals from the
//! room behind it and mirror the lamps in the shape of the ceiling there.
use super::*;
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    platform::collections::HashMap,
    render::render_resource::AsBindGroup,
};

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct OwnNormals {}

impl MaterialExtension for OwnNormals {
    fn enable_prepass() -> bool {
        false
    }

    fn specialize(
        _pipeline: &bevy::pbr::MaterialExtensionPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialExtensionKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        if let Some(fragment) = &mut descriptor.fragment {
            fragment
                .shader_defs
                .retain(|d| d != &"LOAD_PREPASS_NORMALS".into());
        }
        Ok(())
    }
}

type Glass = ExtendedMaterial<StandardMaterial, OwnNormals>;

/// The finish a pane wears now; `install` draws it.
#[derive(Component, Clone, PartialEq, Debug)]
pub(super) struct Glazing(pub(super) Handle<StandardMaterial>);

pub(super) fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Glass>::default())
        .add_systems(PostUpdate, install);
}

fn install(
    mut commands: Commands,
    changed: Query<(Entity, &Glazing), Changed<Glazing>>,
    finishes: Res<Assets<StandardMaterial>>,
    mut glasses: ResMut<Assets<Glass>>,
    mut made: Local<HashMap<AssetId<StandardMaterial>, Handle<Glass>>>,
) {
    if changed.is_empty() {
        return;
    }
    // Another map brings finishes of its own.
    made.retain(|id, _| finishes.contains(*id));
    for (pane, Glazing(finish)) in &changed {
        let Some(base) = finishes.get(finish) else {
            continue;
        };
        let glass = made.entry(finish.id()).or_insert_with(|| {
            glasses.add(Glass {
                base: base.clone(),
                extension: OwnNormals {},
            })
        });
        commands.entity(pane).insert(MeshMaterial3d(glass.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panes_with_one_finish_share_a_glass_and_change_with_it() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<StandardMaterial>()
            .init_asset::<Glass>()
            .add_systems(PostUpdate, install);
        let mut finishes = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
        let whole = finishes.add(scene::glass_material(0x476677, false));
        let cracked = finishes.add(scene::glass_material(0x476677, true));
        let [a, b] = [0, 1].map(|_| app.world_mut().spawn(Glazing(whole.clone())).id());
        app.update();
        let worn = |app: &App, pane| {
            let glass = app.world().get::<MeshMaterial3d<Glass>>(pane).unwrap();
            glass.id()
        };
        let first = worn(&app, a);
        assert_eq!(first, worn(&app, b));
        app.world_mut().get_mut::<Glazing>(a).unwrap().0 = cracked;
        app.update();
        assert_ne!(worn(&app, a), first);
        assert_eq!(worn(&app, b), first);
    }
}
