//! Optional high-detail evidence. Only read the live kit, never feed the
//! reconstructed body or the counterfactuals back into the game.
use super::{Pose, Skin, drivers, injury, kit, net, point, sk, solved};
use crate::sim::Range;
use bevy::prelude::*;
use serde_json::{Value, json};

// Before the terrain-aware bullet path, launch and fly use body unchanged.
// With 2.8 the inherent Body::on takes precedence, just as in injury::fly_moving.
// Remove this compatibility shim once both branches have that method.
#[allow(dead_code)]
trait LevelBody {
    fn on(self, map: &Range) -> Self;
}
impl LevelBody for injury::Body {
    fn on(self, _: &Range) -> Self {
        self
    }
}

pub(super) fn target(p: &net::Pose, map: &Range) -> injury::Body {
    fc_server::rewind::body(p).on(map)
}

pub(super) fn anchors(base: Transform, f: &injury::Figure) -> Pose {
    let mut d = f.drivers();
    d.feet = [-1., 1.].map(|s| f.boot(s) * Quat::from_rotation_y(s * 0.08));
    drivers(base, &d)
}

pub(super) fn detail(
    p: &net::Pose,
    actor: &kit::Remote,
    root: Transform,
    map: &Range,
    body: injury::Body,
    before_hit: Option<&injury::Figure>,
    skin: &Skin,
) -> Value {
    let base = Transform::from_translation(p.feet).with_rotation(Quat::from_rotation_y(p.yaw));
    let mut volumes = vec![];
    body.visit_volumes(|v| volumes.push((v.region, v.right, v.a, v.b, v.radius)));
    // Keep the flag-based server target separate from the eased sights.
    let eased = fc_server::rewind::body_with_aim(p, actor.ads()).on(map);
    let grip = kit::contact::solve_grip(&skin.drivers);
    let bones: Pose = sk::BONES
        .iter()
        .zip(&skin.bones)
        .map(|(bone, &at)| (bone.name, point(at)))
        .collect();
    json!({
        "capsules": volumes,
        "bones": bones,
        "head": point(skin.drivers.head),
        "scale": root.scale,
        "eased": anchors(base, &eased.figure),
        "before_hit": before_hit.map(|f| anchors(root, f)),
        "grip": solved(root, &grip),
        "breath": [actor.breath().wave(), actor.breath().effort()],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rewind_anchors_match_the_limb_test_including_the_wrist_offset() {
        use sk::*;
        let p = net::Pose::of(
            1,
            &crate::sim::Player {
                feet: vec3(3., 0.5, -4.),
                yaw: 0.72,
                ..default()
            },
        );
        let f = target(&p, &Range::default()).figure;
        let base = Transform::from_translation(p.feet).with_rotation(Quat::from_rotation_y(p.yaw));
        let joints = anchors(base, &f);
        let b = solved(base, &solve(&f.drivers()));
        for (name, (at, _)) in joints {
            assert!(at.distance(b[name].0) < 0.01, "{name}");
        }
    }
}
