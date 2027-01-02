//! Teammate spectator (#267): down with no respawn left this round, after the
//! death view and any killcam, watch a living teammate through their eyes.
//! Left and right click cycle through the living teammates in board order.
//! Enemies are never shown, and there is no free camera.
use super::{Controls, hud_style, killcam, scene};
use crate::net::{self, Pose};
use crate::sim::Range;
use bevy::prelude::*;

/// Seconds to stay on a teammate who went down before moving on.
const SWITCH: f32 = 1.5;

#[derive(Resource, Default)]
pub struct Spectate {
    /// The teammate being watched.
    pub target: Option<u64>,
    /// Seconds since the watched teammate went down.
    lost: f32,
}

impl Spectate {
    /// The teammate whose eyes the camera is in, so their body is hidden.
    pub fn eyes(&self, poses: &[Pose]) -> Option<u64> {
        self.target
            .filter(|id| poses.iter().any(|p| p.id == *id && p.alive()))
    }
}

/// The teammate `step` places from `current` in `squad`, skipping the dead.
/// A zero step keeps `current` while they live.
pub fn pick(squad: &[(u64, bool)], current: Option<u64>, step: isize) -> Option<u64> {
    let n = squad.len() as isize;
    let at = current.and_then(|id| squad.iter().position(|(s, _)| *s == id));
    if step == 0 && at.is_some_and(|i| squad[i].1) {
        return current;
    }
    let dir = if step < 0 { -1 } else { 1 };
    // From nowhere, a forward step finds the first and a back step the last.
    let from = at.map_or(if dir > 0 { -1 } else { n }, |i| i as isize);
    (1..=n)
        .map(|k| (from + dir * k).rem_euclid(n) as usize)
        .find(|&i| squad[i].1)
        .map(|i| squad[i].0)
}

/// My teammates in board order, and whether each is up as shown.
fn squad(link: &net::Client, poses: &[Pose]) -> Option<Vec<(u64, bool)>> {
    let scores = link.scores();
    let team = scores.iter().find(|s| s.id == link.id)?.team?;
    Some(
        scores
            .iter()
            .filter(|s| s.team == Some(team) && s.id != link.id)
            .map(|s| (s.id, poses.iter().any(|p| p.id == s.id && p.alive())))
            .collect(),
    )
}

/// Picks the teammate to watch, moves the camera to them and listens from
/// where they stand. Runs after the normal view and the killcam.
#[allow(clippy::too_many_arguments)]
pub fn update(
    link: Option<Res<net::Client>>,
    p: Res<crate::sim::Player>,
    map: Res<Range>,
    killcam: Res<killcam::Killcam>,
    mouse: Res<ButtonInput<MouseButton>>,
    time: Res<Time>,
    mut spectate: ResMut<Spectate>,
    mut c: ResMut<Controls>,
    mut camera: Single<(&mut Transform, &mut Projection), With<Camera3d>>,
) {
    let link = link.filter(|l| l.error.is_none());
    let poses = link.as_ref().map_or(&[][..], |l| l.playback.shown());
    let watching = link
        .as_ref()
        .filter(|l| p.health.hp == 0 && killcam.finished() && l.respawns_left() == Some(0));
    let Some(squad) = watching.and_then(|l| squad(l, poses)) else {
        if spectate.target.take().is_some() {
            c.listener = None;
        }
        c.spectating = false;
        return;
    };
    let step = if mouse.just_pressed(MouseButton::Left) {
        1
    } else if mouse.just_pressed(MouseButton::Right) {
        -1
    } else {
        0
    };
    let up = |id| squad.iter().any(|&(s, alive)| s == id && alive);
    match spectate.target {
        Some(id) if step == 0 && !up(id) && spectate.lost < SWITCH => {
            spectate.lost += time.delta_secs();
        }
        current => {
            if let Some(next) = pick(&squad, current, step) {
                spectate.target = Some(next);
                spectate.lost = 0.;
            }
        }
    }
    c.spectating = spectate.target.is_some();
    let Some(target) = spectate.target else {
        return;
    };
    let orbit = time.elapsed_secs() * 0.4;
    if let Some(view) = killcam::view(&map, poses, target, orbit) {
        *camera.0 = view;
        if let Projection::Perspective(lens) = &mut *camera.1 {
            lens.fov = 1.05;
        }
    }
    c.listener = poses
        .iter()
        .find(|pose| pose.id == target)
        .map(killcam::soldier);
}

#[derive(Component)]
pub struct Panel;
#[derive(Component)]
pub struct Caption;

pub fn setup(mut commands: Commands) {
    let color = scene::color;
    commands
        .spawn((
            Panel,
            Node {
                position_type: PositionType::Absolute,
                display: Display::None,
                left: percent(50.),
                bottom: px(96),
                margin: UiRect::left(px(-200)),
                width: px(400),
                padding: UiRect::axes(px(hud_style::PAD_X), px(10)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(6),
                ..default()
            },
            BackgroundColor(hud_style::PANEL_BG),
            hud_style::panel_outline(hud_style::BORDER_NORMAL),
            bevy::ui::FocusPolicy::Pass,
        ))
        .with_children(|card| {
            card.spawn(hud_style::accent_bar(color(hud_style::ACCENT_NORMAL)));
            card.spawn((
                Text::new("SPECTATING"),
                TextFont {
                    font_size: FontSize::Px(14.),
                    ..default()
                },
                TextColor(color(hud_style::TEXT_SECONDARY)),
            ));
            card.spawn((
                Caption,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(20.),
                    ..default()
                },
                TextColor(color(hud_style::TEXT_PRIMARY)),
                TextLayout::justify(Justify::Center),
            ));
            card.spawn((
                Text::new("LEFT / RIGHT CLICK to switch teammate"),
                TextFont {
                    font_size: FontSize::Px(13.),
                    ..default()
                },
                TextColor(color(hud_style::TEXT_MUTED)),
            ));
        });
}

/// The watched teammate's name, health and weapon.
pub fn caption(score: &net::Score, pose: Option<&Pose>) -> String {
    let hp = pose.map_or(0, |p| p.hp);
    if hp == 0 {
        return format!("{}   DOWN", score.name);
    }
    format!("{}   {hp} HP   {}", score.name, score.weapon)
}

pub fn hud(
    link: Option<Res<net::Client>>,
    spectate: Res<Spectate>,
    mut panel: Single<&mut Node, With<Panel>>,
    mut label: Single<&mut Text, With<Caption>>,
    mut prompt: Single<&mut Node, (With<super::DownPromptPanel>, Without<Panel>)>,
) {
    let watched = link.as_ref().zip(spectate.target).and_then(|(l, id)| {
        let score = l.scores().iter().find(|s| s.id == id)?;
        Some(caption(
            score,
            l.playback.shown().iter().find(|p| p.id == id),
        ))
    });
    let Some(text) = watched else {
        panel.display = Display::None;
        return;
    };
    panel.display = Display::Flex;
    prompt.display = Display::None;
    if label.0 != text {
        label.0 = text;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycling_skips_the_dead_and_wraps_in_board_order() {
        let squad = [(4, true), (7, false), (9, true), (12, true)];
        assert_eq!(pick(&squad, None, 0), Some(4));
        assert_eq!(pick(&squad, None, -1), Some(12));
        assert_eq!(pick(&squad, Some(9), 0), Some(9));
        assert_eq!(pick(&squad, Some(4), 1), Some(9));
        assert_eq!(pick(&squad, Some(9), -1), Some(4));
        assert_eq!(pick(&squad, Some(12), 1), Some(4));
        assert_eq!(pick(&squad, Some(4), -1), Some(12));
        // A teammate who went down hands over to the next one up.
        assert_eq!(pick(&squad, Some(7), 0), Some(9));
        // Someone who left the board starts the cycle again.
        assert_eq!(pick(&squad, Some(99), 0), Some(4));
        let gone = [(4, false), (7, false)];
        assert_eq!(pick(&gone, Some(4), 0), None);
        assert_eq!(pick(&gone, None, 1), None);
        assert_eq!(pick(&[], None, 1), None);
    }

    #[test]
    fn the_caption_names_the_teammate_with_health_and_weapon() {
        let score = net::Score {
            id: 4,
            name: "Ace".into(),
            bot: true,
            alive: true,
            kills: 0,
            deaths: 0,
            team: None,
            assists: 0,
            weapon: "M16A4".into(),
            finish: default(),
            ping: None,
            stats: Default::default(),
        };
        let mut pose = Pose {
            stride: 0.,
            speed: Vec3::ZERO,
            hp: 62,
            id: 4,
            feet: Vec3::ZERO,
            height: 1.75,
            yaw: 0.,
            pitch: 0.,
            lean: 0.,
            jumped: false,
            shuffle: false,
            reload: 0.,
            ammo: 0,
            recoil: 0.,
            aiming: false,
            glasses: false,
            torch: false,
            rocket: false,
            limp: crate::injury::Limp::None,
            action: Default::default(),
            pistol: false,
        };
        assert_eq!(caption(&score, Some(&pose)), "Ace   62 HP   M16A4");
        pose.hp = 0;
        assert_eq!(caption(&score, Some(&pose)), "Ace   DOWN");
        assert_eq!(caption(&score, None), "Ace   DOWN");
    }
}
