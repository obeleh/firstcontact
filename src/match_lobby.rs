//! In-game pre-match and between-round team lobby overlay (Issue #90).
//!
//! Shown automatically on team servers during `Phase::Warmup`, `Phase::Countdown`,
//! and `Phase::Over(_)` (and dismissible with `F4` if a player wants to move
//! around during warmup). Hides automatically the instant `Phase::Live` begins
//! and returns between rounds without disconnecting.

use super::{Controls, browser, hud_style, match_hud, scene, settings};
use crate::net::{self, Match, Phase, Score, Team};
use crate::sim::Range;
use bevy::prelude::*;

#[derive(Resource, Default)]
pub(super) struct MatchLobby {
    pub open: bool,
    pub minimized: bool,
    pub ready: bool,
    last_phase: Option<Phase>,
}

#[derive(Component)]
pub(super) struct Root;

#[derive(Component)]
pub(super) struct HeaderText;

#[derive(Component)]
pub(super) struct GoldRoster;

#[derive(Component)]
pub(super) struct BlueRoster;

#[derive(Component)]
pub(super) struct ReadyBtnLabel;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) enum LobbyButton {
    JoinGold,
    JoinBlue,
    ToggleReady,
    AdminStart,
    MapRange,
    MapEmbassy,
    MapCastle,
}

pub fn should_show(
    game: Option<Match>,
    minimized: bool,
    occluded: bool,
) -> bool {
    let Some(g) = game else {
        return false;
    };
    !minimized
        && !occluded
        && matches!(g.phase, Phase::Warmup | Phase::Countdown | Phase::Over(_))
}

pub fn split_rosters(scores: &[Score], local_id: u64, local_ready: bool) -> (Vec<String>, Vec<String>) {
    let mut gold = Vec::new();
    let mut blue = Vec::new();
    for s in scores {
        let local = s.id == local_id;
        let ready_tag = if local && local_ready { "  [READY]" } else { "" };
        let you_tag = if local { " (you)" } else { "" };
        let line = format!("{}{you_tag}{ready_tag}", s.name);
        match s.team {
            Some(Team::Gold) => gold.push(line),
            Some(Team::Blue) => blue.push(line),
            None => {}
        }
    }
    if gold.is_empty() {
        gold.push("(empty)".into());
    }
    if blue.is_empty() {
        blue.push("(empty)".into());
    }
    (gold, blue)
}

pub fn header_line(map_name: &str, game: Match) -> String {
    let phase = match game.phase {
        Phase::Warmup => "WARMUP — Waiting for players".to_owned(),
        Phase::Countdown => format!("STARTING IN 0:{:02}", game.seconds),
        Phase::Live => format!("LIVE — {}:{:02}", game.seconds / 60, game.seconds % 60),
        Phase::Over(Some(t)) => format!("{} WINS ({} - {})", t.name(), game.score[0], game.score[1]),
        Phase::Over(None) => format!("DRAW ({} - {})", game.score[0], game.score[1]),
    };
    format!("MATCH LOBBY   /   {map_name}   /   {phase}")
}

pub(super) fn setup(mut commands: Commands) {
    let btn = |label: &str, action: LobbyButton, accent: Color| {
        (
            Button,
            action,
            Node {
                padding: UiRect::axes(px(14), px(8)),
                border: UiRect::all(px(1.5)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.08, 0.11, 0.10, 0.96)),
            BorderColor::all(accent),
            children![(
                Text::new(label),
                TextFont {
                    font_size: 13.,
                    ..default()
                },
                TextColor(Color::WHITE),
            )],
        )
    };

    commands
        .spawn((
            Root,
            GlobalZIndex(40),
            Node {
                position_type: PositionType::Absolute,
                top: px(88),
                left: percent(50.),
                margin: UiRect::left(px(-270)),
                width: px(540),
                padding: UiRect::all(px(16)),
                flex_direction: FlexDirection::Column,
                row_gap: px(12),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.035, 0.03, 0.92)),
            hud_style::panel_outline(hud_style::BORDER_NORMAL),
        ))
        .with_children(|root| {
            root.spawn((
                HeaderText,
                Text::new("MATCH LOBBY"),
                TextFont {
                    font_size: 16.,
                    ..default()
                },
                TextColor(scene::color(0xffae53)),
            ));

            // Two-column team roster panel.
            root.spawn(Node {
                width: percent(100.),
                column_gap: px(14),
                ..default()
            })
            .with_children(|cols| {
                cols.spawn((
                    Node {
                        flex_grow: 1.,
                        flex_basis: px(0.),
                        padding: UiRect::all(px(10)),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(6),
                        border: UiRect::all(px(1.)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.14, 0.10, 0.03, 0.55)),
                    BorderColor::all(match_hud::team_color(Team::Gold)),
                ))
                .with_children(|col| {
                    col.spawn((
                        Text::new("GOLD TEAM"),
                        TextFont {
                            font_size: 13.,
                            ..default()
                        },
                        TextColor(match_hud::team_color(Team::Gold)),
                    ));
                    col.spawn((
                        GoldRoster,
                        Text::new(""),
                        TextFont {
                            font_size: 13.,
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                });

                cols.spawn((
                    Node {
                        flex_grow: 1.,
                        flex_basis: px(0.),
                        padding: UiRect::all(px(10)),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(6),
                        border: UiRect::all(px(1.)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.09, 0.16, 0.55)),
                    BorderColor::all(match_hud::team_color(Team::Blue)),
                ))
                .with_children(|col| {
                    col.spawn((
                        Text::new("BLUE TEAM"),
                        TextFont {
                            font_size: 13.,
                            ..default()
                        },
                        TextColor(match_hud::team_color(Team::Blue)),
                    ));
                    col.spawn((
                        BlueRoster,
                        Text::new(""),
                        TextFont {
                            font_size: 13.,
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                });
            });

            // Action button bar.
            root.spawn(Node {
                column_gap: px(10),
                justify_content: JustifyContent::SpaceBetween,
                ..default()
            })
            .with_children(|bar| {
                bar.spawn(btn(
                    "Join GOLD",
                    LobbyButton::JoinGold,
                    match_hud::team_color(Team::Gold),
                ));
                bar.spawn(btn(
                    "Join BLUE",
                    LobbyButton::JoinBlue,
                    match_hud::team_color(Team::Blue),
                ));
                bar.spawn((
                    Button,
                    LobbyButton::ToggleReady,
                    Node {
                        padding: UiRect::axes(px(14), px(8)),
                        border: UiRect::all(px(1.5)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.08, 0.11, 0.10, 0.96)),
                    BorderColor::all(scene::color(0xffae53)),
                    children![(
                        ReadyBtnLabel,
                        Text::new("Ready"),
                        TextFont {
                            font_size: 13.,
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    )],
                ));
                bar.spawn(btn(
                    "Start (Admin)",
                    LobbyButton::AdminStart,
                    Color::srgb(0.55, 0.85, 0.55),
                ));
            });

            // Admin map switcher row (#92).
            root.spawn(Node {
                column_gap: px(8),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|maps_row| {
                maps_row.spawn((
                    Text::new("Switch map (Admin):"),
                    TextFont {
                        font_size: 12.,
                        ..default()
                    },
                    TextColor(scene::color(hud_style::TEXT_MUTED)),
                ));
                maps_row.spawn(btn("Range", LobbyButton::MapRange, hud_style::BORDER_NORMAL));
                maps_row.spawn(btn("Embassy", LobbyButton::MapEmbassy, hud_style::BORDER_NORMAL));
                maps_row.spawn(btn("Castle", LobbyButton::MapCastle, hud_style::BORDER_NORMAL));
            });

            root.spawn((
                Text::new("F4 toggle lobby   |   Chat commands /team gold, /team blue, /ready, /match start also work"),
                TextFont {
                    font_size: 11.,
                    ..default()
                },
                TextColor(scene::color(hud_style::TEXT_MUTED)),
            ));
        });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn update(
    mut lobby: ResMut<MatchLobby>,
    mut link: Option<ResMut<net::Client>>,
    map: Res<Range>,
    prefs: Res<settings::Settings>,
    browser: Res<browser::Browser>,
    controls: Res<Controls>,
    keys: Res<ButtonInput<KeyCode>>,
    mut root_q: Query<&mut Node, With<Root>>,
    mut header_q: Query<
        &mut Text,
        (
            With<HeaderText>,
            Without<GoldRoster>,
            Without<BlueRoster>,
            Without<ReadyBtnLabel>,
        ),
    >,
    mut gold_q: Query<
        &mut Text,
        (
            With<GoldRoster>,
            Without<HeaderText>,
            Without<BlueRoster>,
            Without<ReadyBtnLabel>,
        ),
    >,
    mut blue_q: Query<
        &mut Text,
        (
            With<BlueRoster>,
            Without<HeaderText>,
            Without<GoldRoster>,
            Without<ReadyBtnLabel>,
        ),
    >,
    mut ready_q: Query<
        &mut Text,
        (
            With<ReadyBtnLabel>,
            Without<HeaderText>,
            Without<GoldRoster>,
            Without<BlueRoster>,
        ),
    >,
    interactions: Query<(&Interaction, &LobbyButton), Changed<Interaction>>,
) {
    let occluded = prefs.open || browser.open || controls.feedback || controls.draft.is_some();
    if !occluded && keys.just_pressed(KeyCode::F4) {
        lobby.minimized = !lobby.minimized;
    }

    let game = link
        .as_deref()
        .filter(|l| l.error.is_none() && !l.retrying() && l.id != 0)
        .and_then(|l| l.game());

    let phase = game.map(|g| g.phase);
    if phase != lobby.last_phase {
        // Re-open automatically when returning from a live round to Warmup/Over/Countdown.
        if matches!(phase, Some(Phase::Warmup | Phase::Over(_))) {
            lobby.minimized = false;
            lobby.ready = false;
        }
        lobby.last_phase = phase;
    }

    let visible = should_show(game, lobby.minimized, occluded);
    lobby.open = visible;

    if let Ok(mut node) = root_q.single_mut() {
        node.display = if visible { Display::Flex } else { Display::None };
    }
    if !visible {
        return;
    }

    let Some(game) = game else {
        return;
    };
    let Some(link) = link.as_deref_mut() else {
        return;
    };

    for (interaction, action) in &interactions {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match action {
            LobbyButton::JoinGold => link.say("/team gold".into()),
            LobbyButton::JoinBlue => link.say("/team blue".into()),
            LobbyButton::ToggleReady => {
                lobby.ready = !lobby.ready;
                link.say(if lobby.ready { "/ready" } else { "/unready" }.into());
            }
            LobbyButton::AdminStart => link.say("/match start".into()),
            LobbyButton::MapRange => link.say("/map range".into()),
            LobbyButton::MapEmbassy => link.say("/map embassy".into()),
            LobbyButton::MapCastle => link.say("/map castle".into()),
        }
    }

    if let Ok(mut h) = header_q.single_mut() {
        h.0 = header_line(&format!("{:?}", map.3), game);
    }
    let (gold, blue) = split_rosters(link.scores(), link.id, lobby.ready);
    if let Ok(mut r) = gold_q.single_mut() {
        r.0 = gold.join("\n");
    }
    if let Ok(mut b) = blue_q.single_mut() {
        b.0 = blue.join("\n");
    }
    if let Ok(mut lbl) = ready_q.single_mut() {
        lbl.0 = if lobby.ready { "Unready" } else { "Ready" }.into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lobby_overlay_shows_between_rounds_splits_team_rosters_and_hides_when_live() {
        let warmup = Match {
            phase: Phase::Warmup,
            seconds: 0,
            score: [0, 0],
            limit: 30,
            ..default()
        };
        let countdown = Match {
            phase: Phase::Countdown,
            seconds: 12,
            ..warmup
        };
        let live = Match {
            phase: Phase::Live,
            seconds: 590,
            ..warmup
        };
        let over = Match {
            phase: Phase::Over(Some(Team::Gold)),
            seconds: 8,
            score: [5, 3],
            limit: 5,
            ..warmup
        };
        assert!(should_show(Some(warmup), false, false));
        assert!(should_show(Some(countdown), false, false));
        assert!(should_show(Some(over), false, false));
        assert!(!should_show(Some(live), false, false));
        assert!(!should_show(None, false, false));
        assert!(!should_show(Some(warmup), true, false));

        let scores = vec![
            Score {
                id: 1,
                name: "Finch".into(),
                bot: false,
                alive: true,
                kills: 2,
                deaths: 1,
                team: Some(Team::Gold),
                ..default()
            },
            Score {
                id: 2,
                name: "Viper".into(),
                bot: false,
                alive: true,
                kills: 1,
                deaths: 2,
                team: Some(Team::Blue),
                ..default()
            },
        ];
        let (gold, blue) = split_rosters(&scores, 1, true);
        assert_eq!(gold, vec!["Finch (you)  [READY]"]);
        assert_eq!(blue, vec!["Viper"]);
        assert!(header_line("Embassy", countdown).contains("STARTING IN 0:12"));
    }
}
