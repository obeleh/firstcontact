//! Kill feed at the top right, above the chat panel. Each row reads killer,
//! weapon, modifiers, victim; a death without a killer shows the victim and
//! its cause. Rows that involve the local player are highlighted and stay longer.

use super::{hud_style, match_hud, scene};
use crate::net::{self, Cause, Fighter, Kill};
use bevy::prelude::*;
use std::time::Instant;

/// Rows shown at once. Older rows leave first.
pub const ROWS: usize = 5;
/// Seconds a row stays at full opacity before it fades.
pub const SHOWN: f32 = 5.;
/// Extra seconds for a row that involves the local player.
pub const OWN_EXTRA: f32 = 1.5;
const FADE: f32 = 0.6;
const ROW_BG: Color = Color::srgba(0.015, 0.025, 0.02, 0.45);
const OWN_BG: Color = Color::srgba(0.06, 0.12, 0.09, 0.72);
const CHIP_BG: Color = Color::srgba(1., 1., 1., 0.14);

#[derive(Component)]
pub(super) struct Feed;

/// One row, keyed by when its kill arrived.
#[derive(Component)]
pub(super) struct Row {
    at: Instant,
    life: f32,
    own: bool,
}

/// A coloured part of a row at full opacity; the fade scales its alpha.
#[derive(Component)]
pub(super) struct Tint {
    row: Entity,
    color: Color,
}

pub(super) fn root() -> impl Bundle {
    (
        Feed,
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            row_gap: px(3),
            ..default()
        },
        bevy::ui::FocusPolicy::Pass,
    )
}

pub fn involves(kill: &Kill, me: u64) -> bool {
    kill.victim.id == me || kill.killer.as_ref().is_some_and(|k| k.id == me)
}

/// Seconds before a row starts to fade.
pub fn lifetime(kill: &Kill, me: u64) -> f32 {
    SHOWN + if involves(kill, me) { OWN_EXTRA } else { 0. }
}

pub fn opacity(age: f32, life: f32) -> f32 {
    ((life + FADE - age) / FADE).clamp(0., 1.)
}

/// The kills still on screen, oldest first, at most `ROWS`.
pub fn visible(kills: &[(Instant, Kill)], me: u64, now: Instant) -> Vec<&(Instant, Kill)> {
    let live: Vec<_> = kills
        .iter()
        .filter(|(at, kill)| {
            opacity(now.duration_since(*at).as_secs_f32(), lifetime(kill, me)) > 0.
        })
        .collect();
    live[live.len().saturating_sub(ROWS)..].to_vec()
}

/// The chip text for a cause, then its modifier chips.
pub fn labels(cause: &Cause) -> (&str, Vec<&'static str>) {
    match cause {
        Cause::Rifle {
            weapon,
            headshot,
            wallbang,
        } => {
            let mut extra = vec![];
            if *headshot {
                extra.push("HEADSHOT");
            }
            if *wallbang {
                extra.push("WALLBANG");
            }
            (weapon, extra)
        }
        Cause::Grenade => ("40MM", vec![]),
        Cause::Fall => ("FALL", vec![]),
        Cause::TeamSwitch => ("SWITCHED TEAM", vec![]),
        Cause::Suicide => ("SUICIDE", vec![]),
    }
}

fn name_color(fighter: &Fighter, me: u64) -> Color {
    match fighter.team {
        Some(team) => match_hud::team_color(team),
        None if fighter.id == me => scene::color(hud_style::ACCENT_NORMAL),
        None => scene::color(hud_style::TEXT_PRIMARY),
    }
}

fn spawn_row(feed: &mut ChildSpawnerCommands, at: Instant, kill: &Kill, me: u64) {
    let own = involves(kill, me);
    let mut row = feed.spawn((
        Row {
            at,
            life: lifetime(kill, me),
            own,
        },
        Node {
            align_items: AlignItems::Center,
            column_gap: px(6),
            padding: UiRect::axes(px(8), px(3)),
            ..default()
        },
        BackgroundColor(if own { OWN_BG } else { ROW_BG }),
        bevy::ui::FocusPolicy::Pass,
    ));
    let id = row.id();
    if own {
        row.insert(hud_style::panel_outline(scene::color(
            hud_style::ACCENT_NORMAL,
        )));
    }
    let font = |size: f32| TextFont {
        font_size: size,
        ..default()
    };
    let (weapon, modifiers) = labels(&kill.cause);
    let modifier = scene::color(hud_style::WARN_AMBER);
    row.with_children(|row| {
        let name = |row: &mut ChildSpawnerCommands, fighter: &Fighter| {
            let color = name_color(fighter, me);
            row.spawn((
                Text::new(fighter.name.clone()),
                font(13.),
                TextColor(color),
                Tint { row: id, color },
            ));
        };
        let chip = |row: &mut ChildSpawnerCommands, text: &str, color: Color| {
            row.spawn((
                Node {
                    padding: UiRect::axes(px(5), px(1)),
                    ..default()
                },
                BackgroundColor(CHIP_BG),
                Tint {
                    row: id,
                    color: CHIP_BG,
                },
            ))
            .with_child((
                Text::new(text),
                font(11.),
                TextColor(color),
                Tint { row: id, color },
            ));
        };
        if let Some(killer) = &kill.killer {
            name(row, killer);
        }
        chip(row, weapon, Color::WHITE);
        for text in modifiers {
            chip(row, text, modifier);
        }
        name(row, &kill.victim);
    });
}

pub(super) fn update(
    mut commands: Commands,
    link: Option<Res<net::Client>>,
    feed: Single<(Entity, &mut Node), With<Feed>>,
    mut rows: Query<(Entity, &Row, &mut BackgroundColor, Option<&mut Outline>)>,
    mut tints: Query<(&Tint, Option<&mut TextColor>, Option<&mut BackgroundColor>), Without<Row>>,
) {
    let (root, mut node) = feed.into_inner();
    let Some(link) = link else {
        node.display = Display::None;
        return;
    };
    node.display = Display::Flex;
    let now = Instant::now();
    let shown = visible(link.kills(), link.id, now);
    let current: Vec<_> = rows.iter().map(|(_, row, ..)| row.at).collect();
    if current.iter().ne(shown.iter().map(|(at, _)| at)) {
        for (entity, ..) in &rows {
            commands.entity(entity).despawn();
        }
        commands.entity(root).with_children(|feed| {
            for (at, kill) in &shown {
                spawn_row(feed, *at, kill, link.id);
            }
        });
        return;
    }
    let fade = |row: &Row| opacity(now.duration_since(row.at).as_secs_f32(), row.life);
    let faded = |color: Color, alpha: f32| color.with_alpha(color.alpha() * alpha);
    for (_, row, mut background, outline) in &mut rows {
        let alpha = fade(row);
        background.0 = faded(if row.own { OWN_BG } else { ROW_BG }, alpha);
        if let Some(mut outline) = outline {
            outline.color = faded(scene::color(hud_style::ACCENT_NORMAL), alpha);
        }
    }
    for (tint, text, background) in &mut tints {
        let Ok((_, row, ..)) = rows.get(tint.row) else {
            continue;
        };
        let color = faded(tint.color, fade(row));
        if let Some(mut text) = text {
            text.0 = color;
        } else if let Some(mut background) = background {
            background.0 = color;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::Team;
    use std::time::Duration;

    fn fighter(id: u64) -> Fighter {
        Fighter {
            id,
            name: format!("P{id}"),
            team: Some(Team::Red),
        }
    }

    fn kill(killer: Option<u64>, victim: u64) -> Kill {
        Kill {
            killer: killer.map(fighter),
            cause: Cause::Fall,
            victim: fighter(victim),
        }
    }

    #[test]
    fn rows_fade_after_their_time_and_own_rows_stay_longer() {
        let start = Instant::now();
        let kills = vec![(start, kill(Some(2), 3)), (start, kill(Some(1), 2))];
        let at = |s: f32| start + Duration::from_secs_f32(s);
        assert_eq!(visible(&kills, 1, at(4.)).len(), 2);
        assert!(opacity(SHOWN + 0.3, SHOWN) < 1.);
        let late = visible(&kills, 1, at(SHOWN + 1.));
        assert_eq!(late.len(), 1);
        assert_eq!(late[0].1.killer.as_ref().map(|k| k.id), Some(1));
        assert!(visible(&kills, 1, at(SHOWN + OWN_EXTRA + 1.)).is_empty());
    }

    #[test]
    fn feed_caps_rows_and_keeps_the_newest() {
        let now = Instant::now();
        let kills: Vec<_> = (0..8).map(|i| (now, kill(Some(10 + i), 20 + i))).collect();
        let shown = visible(&kills, 1, now);
        assert_eq!(shown.len(), ROWS);
        assert_eq!(shown[0].1.victim.id, 23);
        assert_eq!(shown[ROWS - 1].1.victim.id, 27);
    }

    #[test]
    fn labels_name_the_weapon_then_modifiers() {
        let shot = Cause::Rifle {
            weapon: "M24 SWS".into(),
            headshot: true,
            wallbang: true,
        };
        assert_eq!(labels(&shot), ("M24 SWS", vec!["HEADSHOT", "WALLBANG"]));
        assert_eq!(labels(&Cause::Fall), ("FALL", vec![]));
        assert_eq!(labels(&Cause::Grenade).0, "40MM");
    }
}
