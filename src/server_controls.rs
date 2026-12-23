//! In-game Server Controls menu for authorized server admins (Issue #93).
//!
//! Opened with `F5` during a live server session. Shows the current map, mode,
//! match phase, human player count, and bot count. Provides buttons to force
//! start/restart/end the match (#35), add or remove bots (#59), and switch maps
//! (#92), with two-click confirmation for disruptive actions. Every action is
//! routed through server-authoritative commands so permissions are always
//! enforced on the server.

use super::{Controls, browser, hud_style, scene, settings};
use crate::net::{self, Match, Phase, Score};
use crate::sim::Range;
use bevy::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdminAction {
    MatchStart,
    MatchRestart,
    MatchEnd,
    AddBot,
    RemoveBot,
    MapRange,
    MapEmbassy,
    MapCastle,
    Close,
}

impl AdminAction {
    pub fn is_disruptive(self) -> bool {
        matches!(
            self,
            Self::MatchRestart
                | Self::MatchEnd
                | Self::MapRange
                | Self::MapEmbassy
                | Self::MapCastle
        )
    }

    pub fn command(self) -> Option<&'static str> {
        match self {
            Self::MatchStart => Some("/match start"),
            Self::MatchRestart => Some("/match restart"),
            Self::MatchEnd => Some("/match end"),
            Self::AddBot => Some("/bots add 3"),
            Self::RemoveBot => Some("/bots remove 1"),
            Self::MapRange => Some("/map range"),
            Self::MapEmbassy => Some("/map embassy"),
            Self::MapCastle => Some("/map castle"),
            Self::Close => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::MatchStart => "Force Start",
            Self::MatchRestart => "Restart Match",
            Self::MatchEnd => "End Match",
            Self::AddBot => "+ Add Bot",
            Self::RemoveBot => "- Remove Bot",
            Self::MapRange => "Map: Range",
            Self::MapEmbassy => "Map: Embassy",
            Self::MapCastle => "Map: Castle",
            Self::Close => "Close (Esc)",
        }
    }
}

#[derive(Resource, Default)]
pub(super) struct ServerControls {
    pub open: bool,
    pub pending_confirm: Option<AdminAction>,
    pub feedback: String,
}

impl ServerControls {
    /// Two-click confirmation for disruptive actions; immediate dispatch for safe ones.
    pub fn trigger(&mut self, action: AdminAction) -> Option<&'static str> {
        if action == AdminAction::Close {
            self.open = false;
            self.pending_confirm = None;
            return None;
        }
        if action.is_disruptive() && self.pending_confirm != Some(action) {
            self.pending_confirm = Some(action);
            self.feedback = format!("Click '{}' again to confirm.", action.label());
            return None;
        }
        self.pending_confirm = None;
        if let Some(cmd) = action.command() {
            self.feedback = format!("Sent {cmd}");
            Some(cmd)
        } else {
            None
        }
    }
}

#[derive(Component)]
pub(super) struct Root;

#[derive(Component)]
pub(super) struct StatusText;

#[derive(Component)]
pub(super) struct FeedbackText;

#[derive(Component)]
pub(super) struct ControlBtn(AdminAction);

pub fn summarize_server(map_name: &str, game: Option<Match>, scores: &[Score]) -> String {
    let humans = scores.iter().filter(|s| !s.bot).count();
    let bots = scores.iter().filter(|s| s.bot).count();
    let (mode, phase) = match game {
        None => ("Deathmatch", "Live".to_owned()),
        Some(g) => (
            "Team Match",
            match g.phase {
                Phase::Warmup => "Warmup".into(),
                Phase::Countdown => format!("Countdown (0:{:02})", g.seconds),
                Phase::Live => format!("Live ({}:{:02})", g.seconds / 60, g.seconds % 60),
                Phase::Over(Some(t)) => format!("Over ({} wins)", t.name()),
                Phase::Over(None) => "Over (Draw)".into(),
            },
        ),
    };
    format!("Map: {map_name}   |   Mode: {mode}   |   Phase: {phase}   |   Players: {humans}   |   Bots: {bots}")
}

pub(super) fn setup(mut commands: Commands) {
    let btn = |action: AdminAction, accent: Color| {
        (
            Button,
            ControlBtn(action),
            Node {
                padding: UiRect::axes(px(12), px(7)),
                border: UiRect::all(px(1.5)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.08, 0.11, 0.10, 0.96)),
            BorderColor::all(accent),
            children![(
                Text::new(action.label()),
                TextFont {
                    font_size: 13.,
                    ..default()
                },
                TextColor(Color::WHITE),
            )],
        )
    };

    let amber = scene::color(0xffae53);
    let warn = Color::srgb(0.95, 0.45, 0.35);

    commands
        .spawn((
            Root,
            GlobalZIndex(45),
            Node {
                position_type: PositionType::Absolute,
                top: px(110),
                left: percent(50.),
                margin: UiRect::left(px(-280)),
                width: px(560),
                padding: UiRect::all(px(16)),
                flex_direction: FlexDirection::Column,
                row_gap: px(10),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.035, 0.03, 0.94)),
            hud_style::panel_outline(hud_style::BORDER_NORMAL),
        ))
        .with_children(|root| {
            root.spawn((
                Text::new("SERVER CONTROLS (ADMIN)"),
                TextFont {
                    font_size: 16.,
                    ..default()
                },
                TextColor(amber),
            ));
            root.spawn((
                StatusText,
                Text::new(""),
                TextFont {
                    font_size: 12.,
                    ..default()
                },
                TextColor(Color::WHITE),
            ));

            // Match actions (#35)
            root.spawn(Node {
                column_gap: px(8),
                ..default()
            })
            .with_children(|row| {
                row.spawn(btn(AdminAction::MatchStart, Color::srgb(0.55, 0.85, 0.55)));
                row.spawn(btn(AdminAction::MatchRestart, warn));
                row.spawn(btn(AdminAction::MatchEnd, warn));
            });

            // Bot controls (#59)
            root.spawn(Node {
                column_gap: px(8),
                ..default()
            })
            .with_children(|row| {
                row.spawn(btn(AdminAction::AddBot, amber));
                row.spawn(btn(AdminAction::RemoveBot, hud_style::BORDER_NORMAL));
            });

            // Map switch controls (#92)
            root.spawn(Node {
                column_gap: px(8),
                ..default()
            })
            .with_children(|row| {
                row.spawn(btn(AdminAction::MapRange, warn));
                row.spawn(btn(AdminAction::MapEmbassy, warn));
                row.spawn(btn(AdminAction::MapCastle, warn));
                row.spawn(btn(AdminAction::Close, hud_style::BORDER_NORMAL));
            });

            root.spawn((
                FeedbackText,
                Text::new("Permissions are enforced on the server. F5 or Esc to close."),
                TextFont {
                    font_size: 12.,
                    ..default()
                },
                TextColor(amber),
            ));
        });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn update(
    mut state: ResMut<ServerControls>,
    mut link: Option<ResMut<net::Client>>,
    map: Res<Range>,
    prefs: Res<settings::Settings>,
    browser: Res<browser::Browser>,
    controls: Res<Controls>,
    keys: Res<ButtonInput<KeyCode>>,
    mut root_q: Query<&mut Node, With<Root>>,
    mut status_q: Query<&mut Text, (With<StatusText>, Without<FeedbackText>)>,
    mut feedback_q: Query<&mut Text, (With<FeedbackText>, Without<StatusText>)>,
    interactions: Query<(&Interaction, &ControlBtn), Changed<Interaction>>,
) {
    let online = link
        .as_deref()
        .is_some_and(|l| l.error.is_none() && !l.retrying() && l.id != 0);
    let occluded = prefs.open || browser.open || controls.feedback || controls.draft.is_some();

    if !online || occluded {
        state.open = false;
        state.pending_confirm = None;
    } else if keys.just_pressed(KeyCode::F5) {
        state.open = !state.open;
        state.pending_confirm = None;
    } else if state.open && keys.just_pressed(KeyCode::Escape) {
        state.open = false;
        state.pending_confirm = None;
    }

    if let Ok(mut node) = root_q.single_mut() {
        node.display = if state.open { Display::Flex } else { Display::None };
    }
    if !state.open {
        return;
    }
    let Some(link) = link.as_deref_mut() else {
        return;
    };

    for (interaction, ControlBtn(action)) in &interactions {
        if *interaction != Interaction::Pressed {
            continue;
        }
        if let Some(cmd) = state.trigger(*action) {
            link.say(cmd.into());
        }
    }

    if let Ok(mut status) = status_q.single_mut() {
        status.0 = summarize_server(&format!("{:?}", map.3), link.game(), link.scores());
    }
    if let Ok(mut fb) = feedback_q.single_mut() && !state.feedback.is_empty() {
        fb.0 = state.feedback.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_controls_confirm_disruptive_actions_and_summarize_match_roster() {
        let mut ctrl = ServerControls {
            open: true,
            ..default()
        };
        // Non-disruptive action dispatches immediately.
        assert_eq!(ctrl.trigger(AdminAction::AddBot), Some("/bots add 3"));
        // Disruptive action requires two clicks to confirm.
        assert_eq!(ctrl.trigger(AdminAction::MapCastle), None);
        assert_eq!(ctrl.pending_confirm, Some(AdminAction::MapCastle));
        assert_eq!(ctrl.trigger(AdminAction::MapCastle), Some("/map castle"));
        assert_eq!(ctrl.pending_confirm, None);

        let scores = vec![
            Score {
                id: 1,
                name: "Admin".into(),
                bot: false,
                alive: true,
                kills: 0,
                deaths: 0,
                team: None,
                ..default()
            },
            Score {
                id: u64::MAX,
                name: "Bot 1".into(),
                bot: true,
                alive: true,
                kills: 0,
                deaths: 0,
                team: None,
                ..default()
            },
        ];
        let summary = summarize_server("Embassy", None, &scores);
        assert!(summary.contains("Map: Embassy"));
        assert!(summary.contains("Players: 1"));
        assert!(summary.contains("Bots: 1"));
    }
}
