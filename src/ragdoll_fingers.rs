//! Preserve the final, fitted grip. Figure::drivers has nominal curls,
//! before the magazine cup, contact fit and trigger-finger pass.
use super::*;
use crate::client::skin::SkinnedBody;

pub(super) struct Finger {
    entity: Entity,
    side: usize,
    from: Transform,
    to: Transform,
}

// Take the previous frame's local transforms exactly once, between
// the lethal pose switch and skin::pose writing the first dead frame.
pub(in crate::client::kit) fn sample(
    bodies: Query<(Entity, &ChildOf), With<SkinnedBody>>,
    children: Query<&Children>,
    bones: Query<(&Name, &Transform)>,
    mut remote: Query<&mut kit::Remote>,
    mut local: Query<&mut kit::LocalShadowBody>,
) {
    for (body, parent) in &bodies {
        let id = parent.parent();
        let mut r = remote.get_mut(id).ok();
        let mut l = local.get_mut(id).ok();
        let fall = r
            .as_mut()
            .and_then(|a| a.collapse.as_mut())
            .or_else(|| l.as_mut().and_then(|a| a.collapse.as_mut()));
        let Some(island) = fall.and_then(|c| c.island.as_mut()) else {
            continue;
        };
        if island.fingers.is_some() {
            continue;
        }
        let mut relaxed = skeleton::rest_drivers();
        relaxed.fingers = island.grips.each_ref().map(|grip| grip.rest);
        let to = skeleton::local(&skeleton::solve(&relaxed));
        let mut fingers = Vec::with_capacity(30);
        for entity in children.iter_descendants(body) {
            let Ok((name, &from)) = bones.get(entity) else {
                continue;
            };
            if !name.starts_with("finger") {
                continue;
            }
            if let Some(i) = skeleton::BONES.iter().position(|b| b.name == name.as_str()) {
                fingers.push(Finger {
                    entity,
                    side: usize::from(name.ends_with(".R")),
                    from,
                    to: to[i],
                });
            }
        }
        // An asset which is still loading has no descendants yet.
        // Leave the sample pending until the hand bones are present.
        if !fingers.is_empty() {
            island.fingers = Some(fingers);
        }
    }
}

impl Finger {
    fn pose(&self, t: f32) -> Transform {
        Transform::from_translation(self.from.translation.lerp(self.to.translation, t))
            .with_rotation(self.from.rotation.slerp(self.to.rotation, t))
            .with_scale(self.from.scale.lerp(self.to.scale, t))
    }
}

// Use the same release clock as the grip force. Interpolate parent-local
// rotations so a glove follows the moving wrist even on a skipped LOD tick.
pub(in crate::client::kit) fn unload(
    remote: Query<&kit::Remote>,
    local: Query<&kit::LocalShadowBody>,
    mut bones: Query<&mut Transform>,
) {
    for c in remote
        .iter()
        .filter_map(|a| a.collapse.as_ref())
        .chain(local.iter().filter_map(|a| a.collapse.as_ref()))
    {
        let Some(island) = &c.island else { continue };
        let Some(fingers) = &island.fingers else {
            continue;
        };
        let open = island
            .grips
            .each_ref()
            .map(|g| super::super::ease(c.elapsed / g.duration));
        for finger in fingers {
            if let Ok(mut bone) = bones.get_mut(finger.entity) {
                bone.set_if_neq(finger.pose(open[finger.side]));
            }
        }
    }
}
