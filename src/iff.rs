//! IFF labels are only for living teammates. Names works through cover.
//! Line of sight and Reticle respect walls, camouflage nets and smoke.

use super::{frag, kit, match_hud, scene};
use crate::net::{self, Iff, Team};
use crate::sim::{self, Range};
use bevy::prelude::*;

/// Half the width of a soldier's body for the crosshair test.
const BODY_RADIUS: f32 = 0.35;
/// Metres above the head where the name sits.
const ABOVE_HEAD: f32 = 0.35;

/// How far along a ray from `eye` in direction `dir` it enters the upright
/// body standing on `feet`, if it does.
fn body_hit(eye: Vec3, dir: Vec3, feet: Vec3, height: f32) -> Option<f32> {
    let r2 = BODY_RADIUS * BODY_RADIUS;
    let flat = dir.with_y(0.);
    let along = flat.length_squared();
    let to = (feet - eye).with_y(0.);
    // Where the ray is within the body's radius, then within its height.
    let (mut enter, mut leave) = if along < 1e-6 {
        if to.length_squared() > r2 {
            return None;
        }
        (0., f32::INFINITY)
    } else {
        let closest = to.dot(flat) / along;
        let miss = (to - flat * closest).length_squared();
        if miss > r2 {
            return None;
        }
        let half = ((r2 - miss) / along).sqrt();
        (closest - half, closest + half)
    };
    if dir.y.abs() < 1e-6 {
        if !(feet.y..=feet.y + height).contains(&eye.y) {
            return None;
        }
    } else {
        let a = (feet.y - eye.y) / dir.y;
        let b = (feet.y + height - eye.y) / dir.y;
        enter = enter.max(a.min(b));
        leave = leave.min(a.max(b));
    }
    (enter > 0. && enter <= leave).then_some(enter)
}

/// The soldier the crosshair rests on: the nearest body along the view ray
/// with no solid in front of it.
fn under_crosshair(map: &Range, eye: Vec3, dir: Vec3, bodies: &[(u64, Vec3, f32)]) -> Option<u64> {
    let (id, t) = bodies
        .iter()
        .filter_map(|&(id, feet, height)| Some((id, body_hit(eye, dir, feet, height)?)))
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    map.ray(eye, dir, t).is_none().then_some(id)
}

fn in_view(
    mode: Iff,
    map: &Range,
    smokes: &[sim::Smoke],
    eye: Vec3,
    feet: Vec3,
    height: f32,
) -> bool {
    mode == Iff::Names
        || sim::body_visible(
            map,
            smokes,
            eye,
            feet,
            height,
            feet + Vec3::Y * (height - 0.2),
        )
}

#[derive(Component)]
pub(super) struct Label;

pub(super) fn setup(mut commands: Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
            bevy::ui::FocusPolicy::Pass,
            // Over the world and night vision, under the HUD and menus.
            GlobalZIndex(-10),
        ))
        .with_children(|root| {
            for _ in 0..net::MAX_PLAYERS {
                root.spawn((
                    Label,
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(13.),
                        ..default()
                    },
                    TextShadow::default(),
                    TextColor(Color::WHITE),
                    Node {
                        position_type: PositionType::Absolute,
                        display: Display::None,
                        ..default()
                    },
                ));
            }
        });
}

type Sources<'w> = (
    Option<Res<'w, net::Client>>,
    Res<'w, super::watch::Watch>,
    Res<'w, super::settings::Settings>,
    Res<'w, super::demo_view::DemoView>,
);

pub(super) fn update(
    (link, watch, prefs, demo): Sources,
    (map, grenades): (Res<Range>, Res<frag::Grenades>),
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    window: Single<&Window>,
    soldiers: Query<(&kit::Remote, &GlobalTransform)>,
    mut bodies: Local<Vec<(u64, Vec3, f32)>>,
    mut labels: Query<(&mut Node, &mut Text, &mut TextColor, &ComputedNode), With<Label>>,
) {
    let mut labels = labels.iter_mut();
    // Never use a viewer preference to relax the live server's policy.
    let source = if let Some(link) = link.as_deref() {
        // A demo's overlay already has names.
        (link.error.is_none() && !demo.overlay())
            .then(|| (link.iff(), link.team(link.id), link.scores(), None))
    } else {
        let mode = prefs.replay_iff();
        watch.recorded_scores().map(|scores| {
            let hidden = watch.shown().and_then(|(_, eyes)| eyes);
            (mode, watch.iff_team(mode), scores, hidden)
        })
    };
    if let Some((mode, Some(mine), scores, hidden)) = source
        && mode != Iff::Off
    {
        let (camera, view) = *camera;
        let eye = view.translation();
        let dir = view.forward().as_vec3();
        bodies.clear();
        bodies.extend(
            soldiers
                .iter()
                .filter(|(soldier, _)| soldier.alive() && Some(soldier.id()) != hidden)
                .map(|(soldier, at)| (soldier.id(), at.translation(), soldier.height())),
        );
        let aimed = (mode == Iff::Reticle)
            .then(|| under_crosshair(&map, eye, dir, &bodies))
            .flatten();
        for &(id, feet, height) in bodies.iter() {
            let Some(score) = scores.iter().find(|s| s.id == id) else {
                continue;
            };
            let theirs = score.team;
            if !mode.names(Some(mine), theirs, aimed == Some(id)) {
                continue;
            }
            // The world renders into an image stretched over the window.
            let Some(ndc) = camera
                .world_to_ndc(view, feet + Vec3::Y * (height + ABOVE_HEAD))
                .filter(|p| (0. ..=1.).contains(&p.z) && p.x.abs() <= 1. && p.y.abs() <= 1.)
            else {
                continue;
            };
            let at = (vec2(ndc.x, -ndc.y) + 1.) / 2. * window.size();
            if !in_view(mode, &map, &grenades.smokes, eye, feet, height) {
                continue;
            }
            let color = match theirs {
                Some(Team::Blue) => match_hud::BLUE,
                _ => match_hud::GOLD,
            };
            let Some((mut node, mut text, mut tint, size)) = labels.next() else {
                break;
            };
            // Centre on the head using last frame's laid-out width.
            let half = size.size().x * size.inverse_scale_factor() / 2.;
            let left = px(at.x - half);
            let top = px(at.y - 16.);
            if node.display != Display::Flex || node.left != left || node.top != top {
                node.display = Display::Flex;
                node.left = left;
                node.top = top;
            }
            if text.0 != score.name {
                text.0.clone_from(&score.name);
            }
            let color = scene::color(color);
            if tint.0 != color {
                tint.0 = color;
            }
        }
    }
    for (mut node, ..) in labels {
        if node.display != Display::None {
            node.display = Display::None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::vec3;

    #[test]
    fn only_teammates_get_names_and_reticle_needs_the_crosshair() {
        use Team::{Blue, Gold};
        for (mode, aimed, named) in [
            (Iff::Names, false, true),
            (Iff::LineOfSight, false, true),
            (Iff::Reticle, false, false),
            (Iff::Reticle, true, true),
            (Iff::Off, true, false),
        ] {
            assert_eq!(mode.names(Some(Blue), Some(Blue), aimed), named, "{mode:?}");
            assert!(
                !mode.names(Some(Blue), Some(Gold), true),
                "{mode:?} named a foe"
            );
            assert!(
                !mode.names(None, None, true),
                "{mode:?} named in free-for-all"
            );
            assert!(
                !mode.names(Some(Blue), None, true),
                "{mode:?} named an unknown"
            );
        }
        for mode in Iff::ALL {
            assert_eq!(Iff::parse(&mode.label().to_uppercase()), Some(mode));
        }
        assert_eq!(Iff::default(), Iff::LineOfSight);
        assert_eq!(Iff::parse("friendly"), Some(Iff::Reticle));
        assert_eq!(Iff::parse("los"), Some(Iff::LineOfSight));
        assert_eq!(Iff::parse("names extra"), None);
    }

    #[test]
    fn the_crosshair_finds_the_nearest_body_and_stops_at_walls() {
        let mut map = Range::layout();
        let eye = vec3(0., 1.6, 0.);
        let ahead = Vec3::NEG_Z;
        let near = (1, vec3(0.2, 0., -4.), 1.8);
        let far = (2, vec3(0., 0., -8.), 1.8);
        let aside = (3, vec3(3., 0., -4.), 1.8);
        assert_eq!(
            under_crosshair(&map, eye, ahead, &[far, near, aside]),
            Some(1)
        );
        assert_eq!(under_crosshair(&map, eye, ahead, &[far, aside]), Some(2));
        assert_eq!(under_crosshair(&map, eye, ahead, &[aside]), None);
        // Over the head and behind the eye miss.
        let up = vec3(0., 0.2, -1.).normalize();
        assert_eq!(under_crosshair(&map, eye, up, &[near]), None);
        assert_eq!(under_crosshair(&map, eye, Vec3::Z, &[near]), None);
        // A crouched body is shorter.
        let low = vec3(0., -0.15, -1.).normalize();
        assert_eq!(
            under_crosshair(&map, eye, low, &[(4, vec3(0., 0., -6.), 1.)]),
            Some(4)
        );
        map.block("wall", vec3(0., 1., -2.), vec3(4., 2., 0.4), 0);
        assert_eq!(under_crosshair(&map, eye, ahead, &[near]), None);
    }

    #[test]
    fn only_names_shows_through_walls_or_dense_smoke() {
        let mut map = Range::layout();
        let eye = vec3(0., 1.6, 0.);
        let feet = vec3(0., 0., -8.);
        for mode in [Iff::Names, Iff::LineOfSight, Iff::Reticle] {
            assert!(in_view(mode, &map, &[], eye, feet, 1.8));
        }
        let mut cloud = sim::Smoke::new(vec3(0., 0., -4.));
        cloud.settle(&map);
        // Four seconds in, the cloud has poured and not begun to thin.
        for _ in 0..(4. / net::DT) as usize {
            cloud.step(net::DT);
        }
        let check = |map: &Range, smoke: &[sim::Smoke]| {
            for mode in [Iff::Names, Iff::LineOfSight, Iff::Reticle] {
                assert_eq!(
                    in_view(mode, map, smoke, eye, feet, 1.8),
                    mode == Iff::Names
                );
            }
        };
        check(&map, &[cloud]);
        map.block("wall", vec3(0., 1.5, -4.), vec3(4., 3., 0.4), 0);
        check(&map, &[]);
    }
}
