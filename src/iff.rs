//! Teammate names above soldiers in the game view (IFF). The player picks
//! when they show: always for visible teammates, only for the teammate under
//! the crosshair, or never. Opponents are never named, and a name never shows
//! through walls, camouflage nets or dense smoke.

use super::{frag, kit, match_hud, scene, settings};
use crate::net::{self, Team};
use crate::sim::{self, Range};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub(super) enum Iff {
    /// Every visible teammate.
    #[default]
    Names,
    /// Only the teammate under the crosshair.
    Friendly,
    Off,
}

impl Iff {
    pub const ALL: [Self; 3] = [Self::Names, Self::Friendly, Self::Off];

    pub fn label(self) -> &'static str {
        match self {
            Self::Names => "Names",
            Self::Friendly => "Friendly",
            Self::Off => "Off",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|mode| mode.label().eq_ignore_ascii_case(name.trim()))
    }

    /// Whether a soldier on `theirs` gets a name for a player on `mine`.
    fn names(self, mine: Option<Team>, theirs: Option<Team>, aimed: bool) -> bool {
        mine.is_some()
            && mine == theirs
            && match self {
                Self::Names => true,
                Self::Friendly => aimed,
                Self::Off => false,
            }
    }
}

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
                        font_size: 13.,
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

pub(super) fn update(
    link: Option<Res<net::Client>>,
    prefs: Res<settings::Settings>,
    map: Res<Range>,
    grenades: Res<frag::Grenades>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    window: Single<&Window>,
    soldiers: Query<(&kit::Remote, &GlobalTransform)>,
    mut labels: Query<(&mut Node, &mut Text, &mut TextColor, &ComputedNode), With<Label>>,
) {
    let mut shown = Vec::new();
    if let Some(link) = link.filter(|l| l.error.is_none()) {
        let (camera, view) = *camera;
        let eye = view.translation();
        let dir = view.forward().as_vec3();
        let bodies: Vec<_> = soldiers
            .iter()
            .filter(|(soldier, _)| soldier.alive())
            .map(|(soldier, at)| (soldier.id(), at.translation(), soldier.height()))
            .collect();
        let mode = prefs.iff();
        let mine = link.team(link.id);
        let aimed = (mode == Iff::Friendly)
            .then(|| under_crosshair(&map, eye, dir, &bodies))
            .flatten();
        for &(id, feet, height) in &bodies {
            let theirs = link.team(id);
            let head = feet + Vec3::Y * (height - 0.2);
            if !mode.names(mine, theirs, aimed == Some(id))
                || !sim::body_visible(&map, &grenades.smokes, eye, feet, height, head)
            {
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
            let Some(score) = link.scores().iter().find(|s| s.id == id) else {
                continue;
            };
            let color = match theirs {
                Some(Team::Blue) => match_hud::BLUE,
                _ => match_hud::GOLD,
            };
            shown.push((score.name.clone(), at, scene::color(color)));
        }
    }
    let mut shown = shown.into_iter();
    for (mut node, mut text, mut color, size) in &mut labels {
        let Some((name, at, tint)) = shown.next() else {
            node.display = Display::None;
            continue;
        };
        // Centre on the head using last frame's laid-out width.
        let half = size.size().x * size.inverse_scale_factor() / 2.;
        node.display = Display::Flex;
        node.left = px(at.x - half);
        node.top = px(at.y - 16.);
        if text.0 != name {
            text.0 = name;
        }
        color.0 = tint;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::vec3;

    #[test]
    fn only_teammates_get_names_and_friendly_needs_the_crosshair() {
        use Team::{Blue, Gold};
        for (mode, aimed, named) in [
            (Iff::Names, false, true),
            (Iff::Friendly, false, false),
            (Iff::Friendly, true, true),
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
        assert_eq!(Iff::parse("bogus"), None);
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
    fn names_never_show_through_walls_or_dense_smoke() {
        let mut map = Range::layout();
        let eye = vec3(0., 1.6, 0.);
        let feet = vec3(0., 0., -8.);
        assert!(sim::body_visible(
            &map,
            &[],
            eye,
            feet,
            1.8,
            feet + Vec3::Y * 1.6
        ));
        let mut cloud = sim::Smoke::new(vec3(0., 0., -4.));
        // Four seconds in, the cloud has poured and not begun to thin.
        for _ in 0..(4. / net::DT) as usize {
            cloud.step(net::DT);
        }
        assert!(!sim::body_visible(
            &map,
            &[cloud],
            eye,
            feet,
            1.8,
            feet + Vec3::Y * 1.6
        ));
        map.block("wall", vec3(0., 1.5, -4.), vec3(4., 3., 0.4), 0);
        assert!(!sim::body_visible(
            &map,
            &[],
            eye,
            feet,
            1.8,
            feet + Vec3::Y * 1.6
        ));
    }
}
