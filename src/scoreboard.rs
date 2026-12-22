//! Held-Tab Deathmatch scoreboard. Owned by `src/client.rs` via
//! `#[path = "scoreboard.rs"] mod scoreboard;`.
//!
//! Visibility rules:
//!  * shown only while the local player holds Tab,
//!  * hidden whenever chat is drafting, the settings menu is open, the server
//!    browser is open, the window has lost focus, or the client has no live
//!    session (offline, joining, reconnecting, disconnected),
//!  * suppressed when the user has rebound Tab to another gameplay action, so
//!    their binding wins instead of fighting the scoreboard.
//!
//! Only rebuild rows when a score or identity changes.

use super::{browser, settings};
use crate::net;
use bevy::prelude::*;

// Palette lifted from the settings panel so the scoreboard reads as part of
// the same HUD family.
const BACKDROP: Color = Color::srgba(0.015, 0.025, 0.022, 0.86);
const PANEL_HEADER: Color = Color::srgba(0.045, 0.058, 0.054, 1.0);
const ROW: Color = Color::srgba(0.070, 0.088, 0.080, 1.0);
const ROW_ALT: Color = Color::srgba(0.058, 0.074, 0.067, 1.0);
const ROW_LOCAL: Color = Color::srgba(0.145, 0.108, 0.048, 1.0);
const AMBER: Color = Color::srgb(1.0, 0.68, 0.33);
const AMBER_SOFT: Color = Color::srgba(0.90, 0.62, 0.26, 1.0);
const TEXT: Color = Color::srgb(0.86, 0.86, 0.82);
const TEXT_DIM: Color = Color::srgb(0.46, 0.48, 0.44);
const TEXT_MUTED: Color = Color::srgb(0.54, 0.58, 0.54);
const TEXT_FAINT: Color = Color::srgb(0.38, 0.43, 0.40);

const COL_K: f32 = 46.;
const COL_D: f32 = 46.;
const COL_KD: f32 = 60.;
const COL_TEAM: f32 = 34.;

#[derive(Component)]
pub(super) struct Root;
#[derive(Component)]
pub(super) struct Title;
#[derive(Component)]
pub(super) struct Summary;
#[derive(Component)]
pub(super) struct Table;
#[derive(Component)]
pub(super) struct Hint;

fn chip(s: &str, color: Color, size: f32) -> impl Bundle {
    (
        Text::new(s),
        TextFont {
            font_size: size,
            ..default()
        },
        TextColor(color),
    )
}

pub(super) fn setup(mut commands: Commands) {
    commands
        .spawn((
            Root,
            GlobalZIndex(35),
            Node {
                position_type: PositionType::Absolute,
                top: px(72),
                left: percent(50.),
                margin: UiRect::left(px(-230)),
                width: px(460),
                padding: UiRect::axes(px(16), px(12)),
                flex_direction: FlexDirection::Column,
                row_gap: px(8),
                display: Display::None,
                ..default()
            },
            BackgroundColor(BACKDROP),
        ))
        .with_children(|root| {
            root.spawn((Node {
                column_gap: px(10),
                align_items: AlignItems::Center,
                padding: UiRect::axes(px(2), px(0)),
                ..default()
            },))
                .with_children(|head| {
                    head.spawn((Title, chip("/// DEATHMATCH", AMBER, 14.)));
                    head.spawn(Node {
                        flex_grow: 1.,
                        ..default()
                    });
                    head.spawn((Summary, chip("", TEXT_MUTED, 11.)));
                });
            root.spawn((
                Node {
                    padding: UiRect::axes(px(10), px(5)),
                    column_gap: px(8),
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(PANEL_HEADER),
            ))
            .with_children(|cols| {
                cols.spawn(Node {
                    flex_grow: 1.,
                    ..default()
                })
                .with_children(|c| {
                    c.spawn(chip("PLAYER", TEXT_FAINT, 10.));
                });
                for (label, width) in [("K", COL_K), ("D", COL_D), ("K/D", COL_KD)] {
                    cols.spawn(Node {
                        width: px(width),
                        justify_content: JustifyContent::End,
                        ..default()
                    })
                    .with_children(|c| {
                        c.spawn(chip(label, TEXT_FAINT, 10.));
                    });
                }
            });
            root.spawn((
                Table,
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(1),
                    ..default()
                },
            ));
            root.spawn(Node {
                padding: UiRect::top(px(2)),
                ..default()
            })
            .with_children(|c| {
                c.spawn((Hint, chip("", TEXT_MUTED, 11.)));
            });
        });
}

pub(super) fn update(
    link: Option<Res<net::Client>>,
    prefs: Res<settings::Settings>,
    browser: Res<browser::Browser>,
    controls: Res<super::Controls>,
    keys: Res<ButtonInput<KeyCode>>,
    window: Query<&Window>,
    mut commands: Commands,
    mut drawn: Local<(u64, Vec<net::Score>, Option<[i32; 2]>)>,
    mut root: Query<&mut Node, (With<Root>, Without<Table>)>,
    mut title: Query<&mut Text, (With<Title>, Without<Summary>, Without<Hint>)>,
    mut summary: Query<&mut Text, (With<Summary>, Without<Hint>, Without<Title>)>,
    mut hint: Query<&mut Text, (With<Hint>, Without<Summary>, Without<Title>)>,
    table_q: Query<(Entity, Option<&Children>), With<Table>>,
) {
    let Ok(mut root_node) = root.single_mut() else {
        return;
    };
    let focused = window.single().map(|w| w.focused).unwrap_or(false);
    let occluded = prefs.open || browser.open || controls.draft.is_some() || !focused;
    let session = link
        .as_ref()
        .filter(|l| l.error.is_none() && !l.retrying() && l.id != 0);
    let rebound = prefs.bound(KeyCode::Tab);
    let holding = keys.pressed(KeyCode::Tab);
    let visible = session.is_some() && !occluded && !rebound && holding;
    root_node.display = if visible {
        Display::Flex
    } else {
        Display::None
    };
    if !visible {
        return;
    }
    let link = session.unwrap();
    let scores = link.scores();
    let teams = link.game().map(|g| g.score);
    if drawn.0 == link.id && drawn.1 == scores && drawn.2 == teams {
        return;
    }
    *drawn = (link.id, scores.to_vec(), teams);
    let alive = scores.iter().filter(|s| s.alive).count();
    if let Ok(mut t) = title.single_mut() {
        t.0 = if teams.is_some() {
            "/// TEAM DEATHMATCH"
        } else {
            "/// DEATHMATCH"
        }
        .into();
    }
    if let Ok(mut t) = summary.single_mut() {
        t.0 = match teams {
            Some([red, blue]) => format!("RED {red}  |  BLUE {blue}  |  {alive} alive"),
            None => format!("{} alive  |  {} players", alive, scores.len()),
        };
    }
    if let Ok(mut t) = hint.single_mut() {
        t.0 = if link.verified_name().is_some() {
            "Hold TAB  |  Release to hide".into()
        } else {
            "Hold TAB  |  Guest session — join from lobby for your nickname".into()
        };
    }
    let Ok((table_e, children)) = table_q.single() else {
        return;
    };
    if let Some(children) = children {
        for child in children.iter() {
            commands.entity(child).despawn();
        }
    }
    commands.entity(table_e).with_children(|rows| {
        for (i, s) in scores.iter().enumerate() {
            let local = s.id == link.id;
            let bg = if local {
                ROW_LOCAL
            } else if i % 2 == 0 {
                ROW
            } else {
                ROW_ALT
            };
            let name_color = if local {
                AMBER
            } else if !s.alive {
                TEXT_DIM
            } else {
                TEXT
            };
            let stat_color = if local {
                AMBER_SOFT
            } else if !s.alive {
                TEXT_DIM
            } else {
                TEXT
            };
            let suffix = if local { "  (you)" } else { "" };
            let name = format!("{}{suffix}", s.name);
            let kd = if s.deaths == 0 {
                s.kills as f32
            } else {
                s.kills as f32 / s.deaths as f32
            };
            rows.spawn((
                Node {
                    padding: UiRect::axes(px(10), px(if scores.len() > 12 { 1 } else { 5 })),
                    column_gap: px(8),
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(bg),
            ))
            .with_children(|row| {
                row.spawn(Node {
                    flex_grow: 1.,
                    ..default()
                })
                .with_children(|c| {
                    if let Some(team) = s.team {
                        c.spawn((
                            chip(&team.name()[..3], super::match_hud::team_color(team), 11.),
                            Node {
                                width: px(COL_TEAM),
                                ..default()
                            },
                        ));
                    }
                    c.spawn(chip(&name, name_color, 13.));
                });
                for (value, width) in [
                    (format!("{}", s.kills), COL_K),
                    (format!("{}", s.deaths), COL_D),
                    (format!("{kd:.2}"), COL_KD),
                ] {
                    row.spawn(Node {
                        width: px(width),
                        justify_content: JustifyContent::End,
                        ..default()
                    })
                    .with_children(|c| {
                        c.spawn(chip(&value, stat_color, 13.));
                    });
                }
            });
        }
    });
}
