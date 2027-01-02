//! Keep access to the solver's private link order inside its module.
use super::{ARM, CHEST, Collapse, GUN, RigBodies, SEAT, SKULL, THIGH};
use crate::client::trace::{self, Pose, point};
use bevy::prelude::*;

fn links(b: &RigBodies, base: Transform) -> Pose {
    let at = |i: usize| point(base * b[i].at);
    let [l, r] = THIGH;
    let [a, z] = ARM;
    Pose::from([
        ("chest", at(CHEST)),
        ("pelvis", at(SEAT)),
        ("neck", at(SKULL)),
        ("hip.L", at(l)),
        ("knee.L", at(l + 1)),
        ("ankle.L", at(l + 2)),
        ("hip.R", at(r)),
        ("knee.R", at(r + 1)),
        ("ankle.R", at(r + 2)),
        ("shoulder.L", at(a)),
        ("elbow.L", at(a + 1)),
        ("wrist.L", at(a + 2)),
        ("shoulder.R", at(z)),
        ("elbow.R", at(z + 1)),
        ("wrist.R", at(z + 2)),
        ("rifle", at(GUN)),
    ])
}

// The boxed island stays put from advance to Last. This key is only used
// within that frame, never dereferenced or exported (even coincident actors
// with identical seeds have separate islands).
#[inline]
pub(super) fn projection(b: &RigBodies, base: Transform, corrected: bool) {
    trace::projection(std::ptr::from_ref(b) as usize, corrected, || links(b, base));
}

impl Collapse {
    pub(in crate::client) fn trace_pose(&self, root: Transform) -> Option<(usize, f32, Pose)> {
        let b = &self.island.as_ref()?.links;
        let base = Transform::from_translation(root.translation - root.rotation * self.shift)
            .with_rotation(root.rotation);
        Some((std::ptr::from_ref(b) as usize, self.elapsed, links(b, base)))
    }
}
