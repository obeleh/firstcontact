//! Keep the boot and webbing shapes generated on scene instantiation.
//!
//! The calf and boot are different scenes of shin.glb. Loading both labels
//! can load the whole file twice. A later completion replaces the same mesh
//! assets, dropping the targets that bind_boot added to the first copy.
//! The head and vest scenes of torso.glb have the same race for bind_belt.
use super::kit;
use bevy::{mesh::morph::MeshMorphWeights, prelude::*};
use std::collections::HashMap;

/// Take a shared, runtime-owned copy as soon as the binder attaches weights,
/// before another load can replace the source. Weights stay per instance.
pub(super) fn preserve(
    added: On<Add<MeshMorphWeights>>,
    mut parts: Query<(&mut Mesh3d, &MeshMorphWeights, Has<kit::Belt>)>,
    joints: Query<&kit::Joint>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut generated: Local<HashMap<AssetId<Mesh>, Handle<Mesh>>>,
) {
    let Ok((mut part, weights, belt)) = parts.get_mut(added.entity) else {
        return;
    };
    let boot = matches!(weights, MeshMorphWeights::Reference(owner)
        if matches!(joints.get(*owner), Ok(kit::Joint::Boot(_))));
    if !boot && !belt {
        return;
    }
    let id = part.id();
    let handle = match generated.entry(id) {
        std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
        std::collections::hash_map::Entry::Vacant(entry) => {
            let Some(source) = meshes.get(id).cloned() else {
                return;
            };
            entry.insert(meshes.add(source))
        }
    };
    part.0 = handle.clone();
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::morph::MorphAttributes;

    #[test]
    fn a_late_scene_load_cannot_erase_the_shared_boot_shapes() {
        let mut world = World::new();
        world.init_resource::<Assets<Mesh>>();
        world.add_observer(preserve);
        let plain = Mesh::from(Cuboid::default());
        let mut shaped = plain.clone();
        shaped.set_morph_targets(vec![MorphAttributes::default(); plain.count_vertices()]);
        let source = world.resource_mut::<Assets<Mesh>>().add(shaped);
        let mut boot = |side| {
            let owner = world.spawn(kit::Joint::Boot(side)).id();
            let mut part = world.spawn(Mesh3d(source.clone()));
            part.insert(MeshMorphWeights::Reference(owner));
            assert!(
                matches!(part.get::<MeshMorphWeights>(), Some(MeshMorphWeights::Reference(id)) if *id == owner)
            );
            part.get::<Mesh3d>().unwrap().0.clone()
        };
        let left = boot(-1.);
        let right = boot(1.);
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        meshes.insert(source.id(), plain).unwrap();
        assert!(meshes.get(&left).unwrap().has_morph_targets());
        assert_eq!(left, right);
        assert_ne!(left, source);
    }
}
