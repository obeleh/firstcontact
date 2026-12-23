//! Held-Tab scoreboard, centred over a translucent panel. Owned by
//! `src/client.rs` via `#[path = "scoreboard.rs"] mod scoreboard;`.
//!
//! Visibility rules:
//!  * shown only while the local player holds Tab,
//!  * hidden whenever chat is drafting, the settings menu is open, the server
//!    browser is open, the window has lost focus, or the client has no live
//!    session (offline, joining, reconnecting, disconnected),
//!  * suppressed when the user has rebound Tab to another gameplay action, so
//!    their binding wins instead of fighting the scoreboard.
//!
//! The header names the mode, map, clock and team scores. Team modes list
//! your team first, then the enemy, whose weapons stay hidden. Free-for-all
//! uses one table. Rows sort by kills, then assists, then fewest deaths.
//! Rows are rebuilt only when what they show changes.

use super::{browser, hud_style, match_hud, settings};
use crate::net::{self, GameMode, Match, Phase, Score, Team};
use bevy::prelude::*;
use std::time::{Duration, Instant};

// Palette lifted from the settings panel so the scoreboard reads as part of
// the same HUD family.
const BACKDROP: Color = Color::srgba(0.015, 0.025, 0.022, 0.85);
const PANEL_HEADER: Color = Color::srgba(0.045, 0.058, 0.054, 0.9);
const ROW: Color = Color::srgba(0.070, 0.088, 0.080, 0.9);
const ROW_ALT: Color = Color::srgba(0.058, 0.074, 0.067, 0.9);
const ROW_LOCAL: Color = Color::srgba(0.145, 0.108, 0.048, 0.95);
const AMBER: Color = Color::srgb(1.0, 0.68, 0.33);
const AMBER_SOFT: Color = Color::srgba(0.90, 0.62, 0.26, 1.0);
const TEXT: Color = Color::srgb(0.86, 0.86, 0.82);
const TEXT_DIM: Color = Color::srgb(0.46, 0.48, 0.44);
const TEXT_MUTED: Color = Color::srgb(0.54, 0.58, 0.54);
const TEXT_FAINT: Color = Color::srgb(0.38, 0.43, 0.40);
const GOOD: Color = Color::srgb(0.49, 0.77, 0.63);
const BAD: Color = Color::srgb(1.0, 0.36, 0.30);

const WIDTH: f32 = 660.;
/// Fixed columns after the name: label and width.
const COLUMNS: [(&str, f32); 6] = [
    ("WEAPON", 86.),
    ("STATUS", 96.),
    ("K", 34.),
    ("D", 34.),
    ("A", 34.),
    ("PING", 50.),
];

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

/// One player's row as drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub name: String,
    pub team: Option<Team>,
    pub weapon: String,
    pub status: (String, Color),
    pub kills: i32,
    pub deaths: u32,
    pub assists: u32,
    pub ping: (String, Color),
    pub local: bool,
    pub alive: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    /// A team's banner: the team, its score, and living players.
    Section(Team, String),
    Columns,
    Line(Line),
}

pub fn mode_title(mode: GameMode) -> &'static str {
    match mode {
        GameMode::Deathmatch => "DEATHMATCH",
        GameMode::Team => "TEAM DEATHMATCH",
        GameMode::Elimination => "ELIMINATION",
        GameMode::Capture => "CAPTURE",
        GameMode::SearchAndDestroy => "SEARCH & DESTROY",
    }
}

/// The right side of the header: team score, clock or phase, map.
pub fn summary(game: Option<Match>, map: &str, players: usize) -> String {
    let Some(game) = game else {
        return format!("{map}  |  {players} players");
    };
    let clock = |s: u32| format!("{}:{:02}", s / 60, s % 60);
    let time = match game.phase {
        Phase::Warmup => "WARMUP".into(),
        Phase::Countdown => format!("starts in {}", clock(game.seconds)),
        Phase::Live => clock(game.seconds),
        Phase::Over(_) => "MATCH OVER".into(),
    };
    let [gold, blue] = game.score;
    format!("GOLD {gold} : {blue} BLUE  |  {time}  |  {map}")
}

fn status(row: &Score, respawns: bool, down: Option<Instant>, now: Instant) -> (String, Color) {
    if row.alive {
        return ("ALIVE".into(), GOOD);
    }
    let delay = if row.bot {
        net::BOT_RESPAWN_DELAY
    } else {
        net::RESPAWN_DELAY
    };
    let left = down.filter(|_| respawns).map_or(Duration::ZERO, |at| {
        delay.saturating_sub(now.duration_since(at))
    });
    if left.is_zero() {
        ("DEAD".into(), TEXT_DIM)
    } else {
        (format!("RESPAWN {}s", left.as_secs_f32().ceil()), AMBER)
    }
}

fn ping(row: &Score) -> (String, Color) {
    match (row.bot, row.ping) {
        (true, _) => ("BOT".into(), TEXT_FAINT),
        (false, None) => ("-".into(), TEXT_FAINT),
        (false, Some(ms)) if ms < 70 => (ms.to_string(), GOOD),
        (false, Some(ms)) if ms < 140 => (ms.to_string(), AMBER),
        (false, Some(ms)) => (ms.to_string(), BAD),
    }
}

/// Everything below the header, in drawing order.
pub fn layout(
    scores: &[Score],
    me: u64,
    game: Option<Match>,
    down: impl Fn(u64) -> Option<Instant>,
    now: Instant,
) -> Vec<Block> {
    let mine = scores.iter().find(|r| r.id == me).and_then(|r| r.team);
    let respawns = game.is_none_or(|g| g.respawns);
    let line = |row: &Score| {
        // Opponents' loadouts stay hidden in team modes.
        let hidden = mine.is_some() && row.team.is_some() && row.team != mine;
        Line {
            name: row.name.clone(),
            team: row.team,
            weapon: if hidden || row.weapon.is_empty() {
                "-".into()
            } else {
                row.weapon.clone()
            },
            status: status(row, respawns, down(row.id), now),
            kills: row.kills,
            deaths: row.deaths,
            assists: row.assists,
            ping: ping(row),
            local: row.id == me,
            alive: row.alive,
        }
    };
    let sorted = |team: Option<Team>| {
        let mut rows: Vec<&Score> = scores.iter().filter(|r| r.team == team).collect();
        rows.sort_by_key(|r| {
            (
                std::cmp::Reverse(r.kills),
                std::cmp::Reverse(r.assists),
                r.deaths,
                r.name.to_lowercase(),
            )
        });
        rows
    };
    let mut blocks = vec![];
    let Some(game) = game else {
        blocks.push(Block::Columns);
        blocks.extend(sorted(None).into_iter().map(|r| Block::Line(line(r))));
        return blocks;
    };
    let first = mine.unwrap_or(Team::Gold);
    let order = [
        first,
        if first == Team::Gold {
            Team::Blue
        } else {
            Team::Gold
        },
    ];
    for team in order {
        let rows = sorted(Some(team));
        let alive = rows.iter().filter(|r| r.alive).count();
        let you = if Some(team) == mine {
            "  (your team)"
        } else {
            ""
        };
        blocks.push(Block::Section(
            team,
            format!(
                "{}  {}{you}  |  {alive} alive",
                team.name(),
                game.score[team.index()]
            ),
        ));
        blocks.push(Block::Columns);
        blocks.extend(rows.into_iter().map(|r| Block::Line(line(r))));
    }
    // Players still choosing a side.
    let unassigned = sorted(None);
    if !unassigned.is_empty() {
        blocks.push(Block::Columns);
        blocks.extend(unassigned.into_iter().map(|r| Block::Line(line(r))));
    }
    blocks
}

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
                left: px(0),
                right: px(0),
                top: px(0),
                bottom: px(0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            bevy::ui::FocusPolicy::Pass,
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: px(WIDTH),
                    max_width: percent(96.),
                    padding: UiRect::axes(px(16), px(12)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(8),
                    ..default()
                },
                BackgroundColor(BACKDROP),
                hud_style::panel_outline(hud_style::BORDER_NORMAL),
            ))
            .with_children(|panel| {
                panel
                    .spawn(Node {
                        column_gap: px(10),
                        align_items: AlignItems::Center,
                        padding: UiRect::axes(px(2), px(0)),
                        ..default()
                    })
                    .with_children(|head| {
                        head.spawn((Title, chip("/// DEATHMATCH", AMBER, 15.)));
                        head.spawn(Node {
                            flex_grow: 1.,
                            ..default()
                        });
                        head.spawn((Summary, chip("", TEXT, 12.)));
                    });
                panel.spawn((
                    Table,
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: px(1),
                        ..default()
                    },
                ));
                panel
                    .spawn(Node {
                        padding: UiRect::top(px(2)),
                        ..default()
                    })
                    .with_children(|c| {
                        c.spawn((Hint, chip("", TEXT_MUTED, 11.)));
                    });
            });
        });
}

fn cell(width: f32) -> Node {
    Node {
        width: px(width),
        justify_content: JustifyContent::End,
        ..default()
    }
}

fn draw(rows: &mut ChildSpawnerCommands, blocks: &[Block]) {
    let mut stripe = 0;
    for block in blocks {
        match block {
            Block::Section(team, label) => {
                stripe = 0;
                rows.spawn((
                    Node {
                        margin: UiRect::top(px(6)),
                        padding: UiRect::axes(px(10), px(4)),
                        ..default()
                    },
                    BackgroundColor(match_hud::team_color(*team).with_alpha(0.18)),
                ))
                .with_child(chip(label, match_hud::team_color(*team), 13.));
            }
            Block::Columns => {
                rows.spawn((
                    Node {
                        padding: UiRect::axes(px(10), px(4)),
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
                    .with_child(chip("PLAYER", TEXT_FAINT, 10.));
                    for (label, width) in COLUMNS {
                        cols.spawn(cell(width))
                            .with_child(chip(label, TEXT_FAINT, 10.));
                    }
                });
            }
            Block::Line(line) => {
                stripe += 1;
                let bg = if line.local {
                    ROW_LOCAL
                } else if stripe % 2 == 1 {
                    ROW
                } else {
                    ROW_ALT
                };
                let (name_color, stat_color) = match (line.local, line.alive) {
                    (true, _) => (AMBER, AMBER_SOFT),
                    (false, false) => (TEXT_DIM, TEXT_DIM),
                    (false, true) => (line.team.map_or(TEXT, match_hud::team_color), TEXT),
                };
                let mut row = rows.spawn((
                    Node {
                        padding: UiRect::axes(px(10), px(5)),
                        column_gap: px(8),
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(bg),
                ));
                if line.local {
                    row.insert(hud_style::panel_outline(AMBER));
                }
                row.with_children(|row| {
                    let suffix = if line.local { "  (you)" } else { "" };
                    row.spawn(Node {
                        flex_grow: 1.,
                        overflow: Overflow::clip_x(),
                        ..default()
                    })
                    .with_child(chip(
                        &format!("{}{suffix}", line.name),
                        name_color,
                        13.,
                    ));
                    let cells = [
                        (line.weapon.clone(), TEXT_MUTED, 11.),
                        (line.status.0.clone(), line.status.1, 11.),
                        (line.kills.to_string(), stat_color, 13.),
                        (line.deaths.to_string(), stat_color, 13.),
                        (line.assists.to_string(), stat_color, 13.),
                        (line.ping.0.clone(), line.ping.1, 12.),
                    ];
                    for ((text, color, size), (_, width)) in cells.into_iter().zip(COLUMNS) {
                        row.spawn(cell(width)).with_child(chip(&text, color, size));
                    }
                });
            }
        }
    }
}

pub(super) fn update(
    link: Option<Res<net::Client>>,
    prefs: Res<settings::Settings>,
    browser: Res<browser::Browser>,
    controls: Res<super::Controls>,
    keys: Res<ButtonInput<KeyCode>>,
    window: Query<&Window>,
    mut commands: Commands,
    mut drawn: Local<(Vec<Block>, String, String)>,
    mut root: Query<&mut Node, (With<Root>, Without<Table>)>,
    mut title: Query<&mut Text, (With<Title>, Without<Summary>, Without<Hint>)>,
    mut summary_text: Query<&mut Text, (With<Summary>, Without<Hint>, Without<Title>)>,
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
    let game = link.game();
    let heading = format!(
        "/// {}",
        mode_title(game.map_or(GameMode::Deathmatch, |g| g.mode))
    );
    let side = summary(game, &format!("{:?}", link.level), scores.len());
    let blocks = layout(
        scores,
        link.id,
        game,
        |id| link.down_since(id),
        Instant::now(),
    );
    if drawn.0 == blocks && drawn.1 == heading && drawn.2 == side {
        return;
    }
    if let Ok(mut t) = title.single_mut() {
        t.0 = heading.clone();
    }
    if let Ok(mut t) = summary_text.single_mut() {
        t.0 = side.clone();
    }
    if let Ok(mut t) = hint.single_mut() {
        t.0 = if link.verified_name().is_some() {
            "Hold TAB  |  Release to hide".into()
        } else {
            "Hold TAB  |  Guest session: join from the lobby for your nickname".into()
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
    commands
        .entity(table_e)
        .with_children(|rows| draw(rows, &blocks));
    *drawn = (blocks, heading, side);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: u64, team: Option<Team>, kills: i32, assists: u32) -> Score {
        Score {
            id,
            name: format!("P{id}"),
            alive: true,
            kills,
            assists,
            team,
            weapon: "M16A4".into(),
            ping: Some(40),
            ..default()
        }
    }

    fn lines(blocks: &[Block]) -> Vec<&Line> {
        blocks
            .iter()
            .filter_map(|b| match b {
                Block::Line(line) => Some(line),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn free_for_all_is_one_table_sorted_by_kills_then_assists() {
        let scores = [row(1, None, 2, 0), row(2, None, 5, 0), row(3, None, 2, 4)];
        let blocks = layout(&scores, 1, None, |_| None, Instant::now());
        assert_eq!(blocks[0], Block::Columns);
        let names: Vec<_> = lines(&blocks).iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["P2", "P3", "P1"]);
        assert!(lines(&blocks)[2].local);
    }

    #[test]
    fn team_modes_put_your_team_first_and_hide_enemy_weapons() {
        let game = Match {
            mode: GameMode::Team,
            respawns: true,
            score: [4, 7],
            ..default()
        };
        let scores = [
            row(1, Some(Team::Gold), 1, 0),
            row(2, Some(Team::Blue), 3, 0),
            row(3, Some(Team::Blue), 0, 0),
        ];
        let blocks = layout(&scores, 2, Some(game), |_| None, Instant::now());
        assert!(
            matches!(&blocks[0], Block::Section(Team::Blue, label) if label.starts_with("BLUE  7  (your team)"))
        );
        let shown = lines(&blocks);
        assert_eq!(shown[0].name, "P2");
        assert_eq!(shown[1].weapon, "M16A4");
        assert_eq!(
            (shown[2].name.as_str(), shown[2].weapon.as_str()),
            ("P1", "-")
        );
        assert_eq!(
            summary(Some(game), "Embassy", 3),
            "GOLD 4 : 7 BLUE  |  WARMUP  |  Embassy"
        );
    }

    #[test]
    fn status_counts_down_to_respawn_only_when_respawns_are_on() {
        let now = Instant::now();
        let mut dead = row(1, None, 0, 0);
        dead.alive = false;
        let down = Some(now - Duration::from_millis(1200));
        assert_eq!(status(&dead, true, down, now).0, "RESPAWN 2s");
        assert_eq!(status(&dead, false, down, now).0, "DEAD");
        assert_eq!(
            status(&dead, true, Some(now - Duration::from_secs(4)), now).0,
            "DEAD"
        );
        dead.bot = true;
        assert_eq!(
            status(&dead, true, Some(now - Duration::from_secs(4)), now).0,
            "RESPAWN 1s"
        );
        assert_eq!(ping(&dead).0, "BOT");
    }
}
