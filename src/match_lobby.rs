//! In-game pre-match and between-round team lobby overlay (Issue #90).
//!
//! Shown automatically on team servers during `Phase::Warmup`, `Phase::Countdown`,
//! and `Phase::Over(_)` (and dismissible with `F4` if a player wants to move
//! around during warmup). Hides automatically the instant `Phase::Live` begins
//! and returns between rounds without disconnecting.

use super::{Controls, browser, hud_style, match_hud, scene, scoreboard, settings};
use crate::client::hud_style::Button;
use crate::net::{self, Match, Phase, Score, Team};
use crate::sim::Range;
use bevy::prelude::*;

#[derive(Resource, Default)]
pub(super) struct MatchLobby {
    pub open: bool,
    pub minimized: bool,
    pub ready: bool,
    last_phase: Option<Phase>,
    pub combo: MapCombo,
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
}

/// One combo box listing every map the server can switch to (#204).
///
/// Closed, it shows the current map, or the one picked to switch to. Opening,
/// scrolling, moving through the list and cancelling never switch maps: a pick
/// only marks the choice, and the admin-only Switch button sends it.
#[derive(Default, Debug, Clone, PartialEq)]
pub(super) struct MapCombo {
    pub open: bool,
    /// The row the keyboard or mouse is on while the list is open.
    pub highlight: usize,
    /// The map picked to switch to; never the current one.
    pub choice: Option<String>,
    /// Shown beside the Switch button, such as why nothing was sent.
    pub note: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ComboKey {
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    Enter,
    Escape,
}

/// Rows the open list shows at once; more scroll.
pub(super) const COMBO_ROWS: usize = 6;
/// Height of one list row in UI pixels.
pub(super) const COMBO_ROW: f32 = 26.;

impl MapCombo {
    pub fn toggle(&mut self, maps: &[String], current: &str) {
        self.open = !self.open;
        if self.open {
            let at = self.choice.as_deref().unwrap_or(current);
            self.highlight = maps.iter().position(|m| m == at).unwrap_or(0);
        }
    }

    /// Mark row `i` as the map to switch to, and close the list.
    pub fn pick(&mut self, i: usize, maps: &[String], current: &str) {
        if let Some(slug) = maps.get(i) {
            self.choice = (slug != current).then(|| slug.clone());
            self.note.clear();
        }
        self.open = false;
    }

    /// Handle a key while the list is open. Returns whether it was used.
    pub fn key(&mut self, key: ComboKey, maps: &[String], current: &str) -> bool {
        if !self.open {
            return false;
        }
        let last = maps.len().saturating_sub(1);
        let page = COMBO_ROWS - 1;
        match key {
            ComboKey::Up => self.highlight = self.highlight.saturating_sub(1),
            ComboKey::Down => self.highlight = (self.highlight + 1).min(last),
            ComboKey::PageUp => self.highlight = self.highlight.saturating_sub(page),
            ComboKey::PageDown => self.highlight = (self.highlight + page).min(last),
            ComboKey::Home => self.highlight = 0,
            ComboKey::End => self.highlight = last,
            ComboKey::Enter => self.pick(self.highlight, maps, current),
            ComboKey::Escape => self.open = false,
        }
        true
    }

    /// Follow the server: drop a choice that became current or went away.
    pub fn sync(&mut self, maps: &[String], current: &str) {
        if self
            .choice
            .as_ref()
            .is_some_and(|c| c == current || !maps.contains(c))
        {
            self.choice = None;
        }
        self.highlight = self.highlight.min(maps.len().saturating_sub(1));
    }

    /// The chat command that switches to the chosen map, for an admin only.
    pub fn confirm(&mut self, admin: bool) -> Option<String> {
        if !admin {
            self.note = "Only server admins can switch maps.".into();
            return None;
        }
        match self.choice.take() {
            Some(slug) => {
                self.note.clear();
                self.open = false;
                Some(format!("/map {slug}"))
            }
            None => {
                self.note = "Pick another map first.".into();
                None
            }
        }
    }
}

/// How a map slug reads in the lobby, the same way the header names the map.
pub fn map_label(slug: &str) -> String {
    let mut chars = slug.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The list's scroll offset that keeps row `row` in view.
pub fn scroll_to(offset: f32, row: usize) -> f32 {
    let top = row as f32 * COMBO_ROW;
    let view = COMBO_ROWS as f32 * COMBO_ROW;
    offset.min(top).max(top + COMBO_ROW - view)
}

/// The list's scroll offset after a wheel turn of `lines`, kept inside `rows`.
pub fn scroll_by(offset: f32, lines: f32, rows: usize) -> f32 {
    let max = (rows.saturating_sub(COMBO_ROWS)) as f32 * COMBO_ROW;
    (offset - lines * COMBO_ROW).clamp(0., max)
}

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum MapControl {
    Toggle,
    Switch,
    Row(usize),
}

#[derive(Component)]
pub(super) struct ComboLabel;

#[derive(Component)]
pub(super) struct ComboList;

#[derive(Component)]
pub(super) struct ComboNote;

pub fn should_show(game: Option<Match>, minimized: bool, occluded: bool) -> bool {
    let Some(g) = game else {
        return false;
    };
    !minimized && !occluded && matches!(g.phase, Phase::Warmup | Phase::Countdown | Phase::Over(_))
}

pub fn split_rosters(
    scores: &[Score],
    local_id: u64,
    local_ready: bool,
) -> (Vec<String>, Vec<String>) {
    let mut gold = Vec::new();
    let mut blue = Vec::new();
    for s in scores {
        let local = s.id == local_id;
        let ready_tag = if local && local_ready {
            "  [READY]"
        } else {
            ""
        };
        let you_tag = if local { " (you)" } else { "" };
        // Reserve room for status even with a long nickname.
        let budget = 36 - you_tag.len() - ready_tag.len();
        let name = s.name.replace(['\r', '\n'], " ");
        let line = format!(
            "{}{you_tag}{ready_tag}",
            hud_style::truncate_name(&name, budget)
        );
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

/// Keep the lobby controls accessible while showing both teams in Tab order.
fn final_standings(scores: &[Score], team: Team, me: u64) -> String {
    let rows = scoreboard::ranked(scores, Some(team));
    if rows.is_empty() {
        return "(empty)".into();
    }
    let mut table = String::from("  K   D   A     DMG  PLAYER");
    for row in rows {
        let tag = if row.id == me { " (you)" } else { "" };
        let name = row.name.replace(['\r', '\n', '\t'], " ");
        table.push_str(&format!(
            "\n{:>3} {:>3} {:>3} {:>7}  {}{tag}",
            row.kills,
            row.deaths,
            row.assists,
            scoreboard::damage(row.stats.damage),
            hud_style::truncate_name(&name, 20 - tag.len()),
        ));
    }
    table
}

pub fn header_line(map_name: &str, game: Match) -> String {
    let phase = match game.phase {
        Phase::Warmup => "WARMUP — Waiting for players".to_owned(),
        Phase::Countdown => format!("STARTING IN 0:{:02}", game.seconds),
        Phase::Live => format!("LIVE — {}:{:02}", game.seconds / 60, game.seconds % 60),
        Phase::Over(Some(t)) => {
            format!("{} WINS ({} - {})", t.name(), game.score[0], game.score[1])
        }
        Phase::Over(None) => format!("DRAW ({} - {})", game.score[0], game.score[1]),
    };
    let title = if matches!(game.phase, Phase::Over(_)) {
        "FINAL SCOREBOARD"
    } else {
        "MATCH LOBBY"
    };
    format!("/// {title}   /   {map_name}   /   {phase}")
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
            BackgroundColor(hud_style::MENU_BUTTON),
            BorderColor::all(accent),
            children![(
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(13.),
                    ..default()
                },
                TextColor(hud_style::MENU_TEXT),
            )],
        )
    };

    commands
        .spawn((
            Root,
            GlobalZIndex(40),
            UiTransform::from_translation(Val2::percent(-50., 0.)),
            Node {
                position_type: PositionType::Absolute,
                top: px(68),
                left: percent(50.),
                width: px(840),
                max_width: percent(96.),
                padding: UiRect::all(px(16)),
                flex_direction: FlexDirection::Column,
                row_gap: px(12),
                display: Display::None,
                ..default()
            },
            BackgroundColor(hud_style::MENU_PANEL),
            hud_style::panel_outline(hud_style::BORDER_NORMAL),
        ))
        .with_children(|root| {
            root.spawn((
                HeaderText,
                Text::new("MATCH LOBBY"),
                TextFont {
                    font_size: FontSize::Px(16.),
                    ..default()
                },
                TextColor(hud_style::MENU_TITLE),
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
                            font_size: FontSize::Px(13.),
                            ..default()
                        },
                        TextColor(match_hud::team_color(Team::Gold)),
                    ));
                    col.spawn((
                        GoldRoster,
                        Text::new(""),
                        TextFont {
                            font_size: FontSize::Px(13.),
                            ..default()
                        },
                        TextColor(hud_style::MENU_TEXT),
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
                            font_size: FontSize::Px(13.),
                            ..default()
                        },
                        TextColor(match_hud::team_color(Team::Blue)),
                    ));
                    col.spawn((
                        BlueRoster,
                        Text::new(""),
                        TextFont {
                            font_size: FontSize::Px(13.),
                            ..default()
                        },
                        TextColor(hud_style::MENU_TEXT),
                    ));
                });
            });

            // Action button bar.
            root.spawn(Node {
                column_gap: px(10),
                flex_wrap: FlexWrap::Wrap,
                row_gap: px(6),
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
                bar.spawn(super::kit_menu::open_button());
                bar.spawn(super::theater::open_button());
                bar.spawn((
                    Button,
                    LobbyButton::ToggleReady,
                    Node {
                        padding: UiRect::axes(px(14), px(8)),
                        border: UiRect::all(px(1.5)),
                        ..default()
                    },
                    BackgroundColor(hud_style::MENU_BUTTON),
                    BorderColor::all(hud_style::MENU_TITLE),
                    children![(
                        ReadyBtnLabel,
                        Text::new("Ready"),
                        TextFont {
                            font_size: FontSize::Px(13.),
                            ..default()
                        },
                        TextColor(hud_style::MENU_TEXT),
                    )],
                ));
                bar.spawn(btn(
                    "Start (Admin)",
                    LobbyButton::AdminStart,
                    Color::srgb(0.55, 0.85, 0.55),
                ));
            });

            // Map combo box (#92, #204).
            root.spawn(Node {
                column_gap: px(8),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|maps_row| {
                maps_row.spawn((
                    Text::new("Map:"),
                    TextFont {
                        font_size: FontSize::Px(12.),
                        ..default()
                    },
                    TextColor(scene::color(hud_style::TEXT_MUTED)),
                ));
                maps_row.spawn((
                    Button,
                    MapControl::Toggle,
                    Node {
                        width: px(280),
                        padding: UiRect::axes(px(10), px(6)),
                        border: UiRect::all(px(1.5)),
                        justify_content: JustifyContent::SpaceBetween,
                        ..default()
                    },
                    BackgroundColor(hud_style::MENU_BUTTON),
                    BorderColor::all(hud_style::BORDER_NORMAL),
                    children![
                        (
                            ComboLabel,
                            Text::new(""),
                            TextFont {
                                font_size: FontSize::Px(13.),
                                ..default()
                            },
                            TextColor(hud_style::MENU_TEXT),
                        ),
                        (
                            Text::new("[v]"),
                            TextFont {
                                font_size: FontSize::Px(13.),
                                ..default()
                            },
                            TextColor(scene::color(hud_style::TEXT_MUTED)),
                        )
                    ],
                ));
                maps_row.spawn((
                    Button,
                    MapControl::Switch,
                    Node {
                        padding: UiRect::axes(px(14), px(6)),
                        border: UiRect::all(px(1.5)),
                        ..default()
                    },
                    BackgroundColor(hud_style::MENU_BUTTON),
                    BorderColor::all(Color::srgb(0.55, 0.85, 0.55)),
                    children![(
                        Text::new("Switch (Admin)"),
                        TextFont {
                            font_size: FontSize::Px(13.),
                            ..default()
                        },
                        TextColor(hud_style::MENU_TEXT),
                    )],
                ));
                maps_row.spawn((
                    ComboNote,
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(11.),
                        ..default()
                    },
                    TextColor(scene::color(hud_style::TEXT_MUTED)),
                ));
            });
            root.spawn((
                ComboList,
                Node {
                    flex_direction: FlexDirection::Column,
                    width: px(280),
                    max_height: px(COMBO_ROWS as f32 * COMBO_ROW),
                    margin: UiRect::left(px(38)),
                    overflow: Overflow::scroll_y(),
                    display: Display::None,
                    ..default()
                },
                ScrollPosition::default(),
                BackgroundColor(Color::srgba(0.05, 0.07, 0.06, 0.98)),
            ));

            root.spawn((
                Text::new("F4 toggle lobby   |   Chat commands /team gold, /team blue, /ready, /match start also work"),
                TextFont {
                    font_size: FontSize::Px(11.),
                    ..default()
                },
                TextColor(scene::color(hud_style::TEXT_MUTED)),
            ));
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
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
        node.display = if visible {
            Display::Flex
        } else {
            Display::None
        };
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
        }
    }

    if let Ok(mut h) = header_q.single_mut() {
        h.0 = header_line(&map.title(), game);
    }
    let (gold, blue) = if matches!(game.phase, Phase::Over(_)) {
        (
            final_standings(link.scores(), Team::Gold, link.id),
            final_standings(link.scores(), Team::Blue, link.id),
        )
    } else {
        let (gold, blue) = split_rosters(link.scores(), link.id, lobby.ready);
        (gold.join("\n"), blue.join("\n"))
    };
    if let Ok(mut r) = gold_q.single_mut() {
        r.set_if_neq(Text::new(gold));
    }
    if let Ok(mut b) = blue_q.single_mut() {
        b.set_if_neq(Text::new(blue));
    }
    if let Ok(mut lbl) = ready_q.single_mut() {
        lbl.0 = if lobby.ready { "Unready" } else { "Ready" }.into();
    }
}

/// Drive the map combo box (#204): refresh the server's list each time the
/// lobby opens, let anyone browse it with the mouse, wheel or keyboard, and
/// let an admin confirm a switch.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn map_combo(
    mut commands: Commands,
    mut lobby: ResMut<MatchLobby>,
    mut link: Option<ResMut<net::Client>>,
    map: Res<Range>,
    keys: Res<ButtonInput<KeyCode>>,
    wheel: Res<bevy::input::mouse::AccumulatedMouseScroll>,
    mut was_open: Local<bool>,
    mut shown: Local<Vec<String>>,
    interactions: Query<(&Interaction, &MapControl), Changed<Interaction>>,
    mut list: Single<(Entity, &mut Node, &mut ScrollPosition), With<ComboList>>,
    mut controls: Query<
        (
            &MapControl,
            &mut Node,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        Without<ComboList>,
    >,
    mut label: Single<&mut Text, (With<ComboLabel>, Without<ComboNote>)>,
    mut note: Single<&mut Text, (With<ComboNote>, Without<ComboLabel>)>,
) {
    let open = lobby.open;
    if open && !*was_open {
        lobby.combo = MapCombo::default();
        if let Some(link) = link.as_deref_mut() {
            link.request_maps();
        }
    }
    *was_open = open;
    let (list_entity, list_node, scroll) = &mut *list;
    let Some(link) = link.as_deref_mut().filter(|_| open) else {
        list_node.display = Display::None;
        return;
    };
    let (maps, current) = link
        .maps()
        .map(|(m, c)| (m.to_vec(), c.to_owned()))
        .unwrap_or_default();

    let changed = *shown != maps;
    if changed {
        // Keep keyboard selection on the same slug across insertions.
        let combo = &mut lobby.combo;
        if combo.open {
            combo.highlight = shown
                .get(combo.highlight)
                .and_then(|slug| maps.iter().position(|m| m == slug))
                .unwrap_or(0);
        }
        commands.entity(*list_entity).despawn_related::<Children>();
        commands.entity(*list_entity).with_children(|list| {
            for (i, slug) in maps.iter().enumerate() {
                list.spawn((
                    Button,
                    MapControl::Row(i),
                    Node {
                        height: px(COMBO_ROW),
                        flex_shrink: 0.,
                        padding: UiRect::horizontal(px(10)),
                        border: UiRect::left(px(3)),
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                    BorderColor::all(Color::NONE),
                    children![(
                        Text::new(hud_style::truncate_name(&map_label(slug), 30)),
                        TextFont {
                            font_size: FontSize::Px(13.),
                            ..default()
                        },
                        TextColor(hud_style::MENU_TEXT),
                    )],
                ));
            }
        });
        scroll.0.y = scroll_to(0., combo.highlight);
        *shown = maps.clone();
    }

    let combo = &mut lobby.combo;
    combo.sync(&maps, &current);
    for (interaction, control) in &interactions {
        match (interaction, control) {
            (Interaction::Pressed, MapControl::Toggle) => {
                combo.toggle(&maps, &current);
                if combo.open {
                    scroll.0.y = scroll_to(scroll.0.y, combo.highlight);
                }
            }
            (Interaction::Pressed, MapControl::Row(i)) if !changed => {
                combo.pick(*i, &maps, &current)
            }
            (Interaction::Pressed, MapControl::Switch) => {
                if let Some(command) = combo.confirm(link.admin()) {
                    link.say(command);
                }
            }
            (Interaction::Hovered, MapControl::Row(i)) if combo.open && !changed => {
                combo.highlight = *i
            }
            _ => {}
        }
    }
    let pressed = [
        (KeyCode::ArrowUp, ComboKey::Up),
        (KeyCode::ArrowDown, ComboKey::Down),
        (KeyCode::PageUp, ComboKey::PageUp),
        (KeyCode::PageDown, ComboKey::PageDown),
        (KeyCode::Home, ComboKey::Home),
        (KeyCode::End, ComboKey::End),
        (KeyCode::Enter, ComboKey::Enter),
        (KeyCode::NumpadEnter, ComboKey::Enter),
        (KeyCode::Escape, ComboKey::Escape),
    ];
    for (code, key) in pressed {
        if !(changed && key == ComboKey::Enter)
            && keys.just_pressed(code)
            && combo.key(key, &maps, &current)
        {
            scroll.0.y = scroll_to(scroll.0.y, combo.highlight);
        }
    }
    if combo.open && wheel.delta.y != 0. {
        let lines = match wheel.unit {
            bevy::input::mouse::MouseScrollUnit::Line => wheel.delta.y,
            bevy::input::mouse::MouseScrollUnit::Pixel => wheel.delta.y / COMBO_ROW,
        };
        scroll.0.y = scroll_by(scroll.0.y, lines, maps.len());
    }

    list_node.display = if combo.open && !maps.is_empty() {
        Display::Flex
    } else {
        Display::None
    };
    label.0 = match &combo.choice {
        Some(slug) => format!(
            "{} (picked)",
            hud_style::truncate_name(&map_label(slug), 20)
        ),
        None => hud_style::truncate_name(&map.title(), 29),
    };
    note.0 = if !combo.note.is_empty() {
        combo.note.clone()
    } else if link.maps().is_none() {
        "Loading maps...".into()
    } else if combo.choice.is_some() && link.admin() {
        "Switch loads it for everyone.".into()
    } else {
        String::new()
    };
    let amber = hud_style::MENU_TITLE;
    let green = Color::srgb(0.55, 0.85, 0.55);
    for (control, mut node, mut fill, mut border) in &mut controls {
        match *control {
            MapControl::Switch => {
                node.display = if link.admin() {
                    Display::Flex
                } else {
                    Display::None
                };
            }
            MapControl::Row(i) => {
                let slug = maps.get(i).map(String::as_str);
                fill.0 = if combo.open && i == combo.highlight {
                    Color::srgba(0.25, 0.32, 0.28, 0.95)
                } else {
                    Color::NONE
                };
                *border = BorderColor::all(if slug.is_some() && slug == combo.choice.as_deref() {
                    green
                } else if slug == Some(current.as_str()) {
                    amber
                } else {
                    Color::NONE
                });
            }
            MapControl::Toggle => {}
        }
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
        assert!(header_line("Embassy", over).contains("FINAL SCOREBOARD"));
        let mut final_scores = scores.to_vec();
        let mut leader = scores[0].clone();
        leader.id = 3;
        leader.name = "Ace".into();
        leader.assists = 3;
        leader.stats.damage = 1234;
        final_scores.push(leader);
        let table = final_standings(&final_scores, Team::Gold, 1);
        let mut lines = table.lines().skip(1);
        assert_eq!(
            lines.next().unwrap().split_whitespace().collect::<Vec<_>>(),
            ["2", "1", "3", "1,234", "Ace"]
        );
        assert!(lines.next().unwrap().ends_with("Finch (you)"));
        assert!(lines.next().is_none());
        let mut long = scores.clone();
        long[0].name = "名".repeat(64);
        let line = &split_rosters(&long, 1, true).0[0];
        assert_eq!(line.chars().count(), 36);
        assert!(line.ends_with("... (you)  [READY]"));
        assert!(header_line("Embassy", countdown).contains("STARTING IN 0:12"));
    }

    #[test]
    fn map_combo_lists_every_server_map_and_only_an_admin_confirms_a_switch() {
        let maps: Vec<String> = [
            "castle",
            "docks",
            "embassy",
            "range",
            "river",
            "wilderness",
            "zz-upload",
        ]
        .map(String::from)
        .to_vec();
        let mut combo = MapCombo::default();

        // Opening lands on the current map; browsing and cancelling switch nothing.
        combo.toggle(&maps, "river");
        assert!(combo.open);
        assert_eq!(combo.highlight, 4);
        for key in [
            ComboKey::Down,
            ComboKey::Down,
            ComboKey::Up,
            ComboKey::End,
            ComboKey::Home,
        ] {
            assert!(combo.key(key, &maps, "river"));
        }
        assert_eq!(combo.highlight, 0);
        assert!(combo.key(ComboKey::Escape, &maps, "river"));
        assert!(!combo.open);
        assert_eq!(combo.choice, None);
        assert!(
            !combo.key(ComboKey::Down, &maps, "river"),
            "keys pass through when closed"
        );
        assert_eq!(combo.confirm(true), None, "nothing picked, nothing sent");

        // Keyboard: page down past the end clamps; Enter picks and closes.
        combo.toggle(&maps, "river");
        combo.key(ComboKey::PageDown, &maps, "river");
        assert_eq!(combo.highlight, 6);
        combo.key(ComboKey::Up, &maps, "river");
        combo.key(ComboKey::Enter, &maps, "river");
        assert!(!combo.open);
        assert_eq!(combo.choice.as_deref(), Some("wilderness"));

        // A player who is not an admin cannot confirm it.
        assert_eq!(combo.confirm(false), None);
        assert!(combo.note.contains("admin"));
        assert_eq!(combo.choice.as_deref(), Some("wilderness"));
        // An admin can, exactly once.
        assert_eq!(combo.confirm(true).as_deref(), Some("/map wilderness"));
        assert_eq!(combo.confirm(true), None);

        // Picking the current map is no choice at all; reopening starts on the pick.
        combo.pick(4, &maps, "river");
        assert_eq!(combo.choice, None);
        combo.pick(3, &maps, "river");
        combo.toggle(&maps, "river");
        assert_eq!(combo.highlight, 3);

        // The server moves on: a choice that became current, or vanished, is dropped.
        combo.sync(&maps, "range");
        assert_eq!(combo.choice, None);
        combo.pick(6, &maps, "range");
        combo.highlight = 6;
        combo.sync(&maps[..3], "range");
        assert_eq!((combo.choice.as_deref(), combo.highlight), (None, 2));
    }

    #[test]
    fn map_list_scrolls_to_keep_the_highlight_in_view() {
        let view = COMBO_ROWS as f32 * COMBO_ROW;
        // Rows already in view do not move the list.
        assert_eq!(scroll_to(0., 0), 0.);
        assert_eq!(scroll_to(0., COMBO_ROWS - 1), 0.);
        // Moving below the view brings that row to the bottom edge, above to the top.
        assert_eq!(scroll_to(0., 10), 11. * COMBO_ROW - view);
        assert_eq!(scroll_to(11. * COMBO_ROW - view, 2), 2. * COMBO_ROW);
        // The wheel scrolls a row per line, never past either end.
        assert_eq!(scroll_by(0., 1., 20), 0.);
        assert_eq!(scroll_by(0., -3., 20), 3. * COMBO_ROW);
        assert_eq!(scroll_by(0., -100., 20), 14. * COMBO_ROW);
        assert_eq!(scroll_by(0., -3., 4), 0., "a short list does not scroll");
        // Slugs read like the header names the map.
        assert_eq!(map_label("river"), "River");
        assert_eq!(map_label("zz-upload"), "Zz-upload");
    }
}
