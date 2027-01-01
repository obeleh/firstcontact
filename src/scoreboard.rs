//! Held-Tab scoreboard, centred over a translucent panel. Owned by
//! `src/client.rs` via `#[path = "scoreboard.rs"] mod scoreboard;`.
//!
//! Hold the configured scoreboard key in a live session or recording.
//! Chat, settings, the browser and loss of focus hide the board.
//!
//! The header names the mode, map, clock and team scores. Team modes list
//! your team first, then the enemy, whose weapons stay hidden. Free-for-all
//! uses one table. Rows sort by kills, then assists, then fewest deaths.
//! Rows are rebuilt only when what they show changes.
//!
//! Each row shows health and status (#501), the weapon as its silhouette,
//! then K, D and A, then K/D,
//! damage dealt, hit and headshot percentages and the killstreak (#284).

use super::kill_feed::{self, Icon, IconCache};
use super::{browser, hud_style, match_hud, settings};
use crate::net::{self, GameMode, Match, Phase, Score, Team};
use bevy::prelude::*;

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
const WIDTH: f32 = 960.;
/// Fixed columns after the name: label and width.
const COLUMNS: [(&str, f32); 12] = [
    ("HP", 30.),
    ("STATUS", 96.),
    ("WEAPON", 122.),
    ("K", 30.),
    ("D", 30.),
    ("A", 30.),
    ("K/D", 42.),
    ("DMG", 50.),
    ("HIT%", 42.),
    ("HS%", 42.),
    ("STREAK", 56.),
    ("PING", 44.),
];
/// A streak earns a flame at five kills and a pulsing flame at ten.
const HOT: u32 = 5;
const BLAZING: u32 = 10;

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

#[derive(Component)]
pub(super) struct PulsingFlame;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flame {
    None,
    Steady,
    Pulsing,
}

/// One player's row as drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub name: String,
    pub team: Option<Team>,
    pub weapon: String,
    pub supplies: Option<net::Supplies>,
    pub status: (String, Color),
    pub kills: i32,
    pub deaths: u32,
    pub assists: u32,
    pub kd: String,
    pub damage: String,
    pub hit: String,
    pub headshots: String,
    /// The streak cell’s text and flame treatment.
    pub streak: (String, Flame),
    pub ping: (String, Color),
    pub local: bool,
    pub alive: bool,
}

/// Kills per death to two places. No deaths yet divides by one.
pub fn kd(kills: i32, deaths: u32) -> String {
    format!("{:.2}", kills as f32 / deaths.max(1) as f32)
}

/// `part` of `whole` as a rounded percentage. Nothing out of nothing is 0%.
pub fn percentage(part: u32, whole: u32) -> String {
    format!("{:.0}%", part as f32 / whole.max(1) as f32 * 100.)
}

/// Damage in health points: exact with thousands separators below 10,000,
/// then thousands to one place, then millions to two.
pub fn damage(hp: u32) -> String {
    if hp < 10_000 {
        let digits = hp.to_string();
        let mut out = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push(',');
            }
            out.push(c);
        }
        return out;
    }
    let thousands = format!("{:.1}", hp as f64 / 1e3);
    // 999,960 would round up to "1000.0k": that is a million.
    if hp < 1_000_000 && thousands != "1000.0" {
        format!("{thousands}k")
    } else {
        format!("{:.2}M", hp as f64 / 1e6)
    }
}

/// The streak cell and its flame: pulsing from ten.
pub fn streak(current: u32) -> (String, Flame) {
    let flame = match current {
        BLAZING.. => Flame::Pulsing,
        HOT.. => Flame::Steady,
        _ => Flame::None,
    };
    (current.to_string(), flame)
}

/// A handful per scoreboard, so the size gap between variants costs little.
#[allow(clippy::large_enum_variant)]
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

/// How a soldier is doing and its colour, here and over their head with O.
pub fn status(hp: Option<u8>) -> (String, Color) {
    let (label, tint) = match hp {
        None => ("-", TEXT_DIM),
        Some(0) => ("DEAD", Color::srgba(0.50, 0.55, 0.55, 0.6)),
        Some(1..=34) => ("CRITICAL", Color::srgb(0.91, 0.30, 0.24)),
        Some(35..=69) => ("WOUNDED", Color::srgb(0.95, 0.77, 0.06)),
        Some(_) => ("HEALTHY", Color::srgb(0.18, 0.80, 0.44)),
    };
    (label.into(), tint)
}

fn ping(row: &Score) -> (String, Color) {
    match (row.bot, row.ping) {
        (true, _) => ("BOT".into(), TEXT_FAINT),
        (false, None) => ("-".into(), TEXT_FAINT),
        (false, Some(ms)) => (ms.to_string(), hud_style::ping_color(ms.into())),
    }
}

pub(super) fn ranked(scores: &[Score], team: Option<Team>) -> Vec<&Score> {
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
}

/// Everything below the header, in drawing order.
pub fn layout(
    scores: &[Score],
    me: u64,
    game: Option<Match>,
    private: &[net::Supplies],
) -> Vec<Block> {
    let mine = scores.iter().find(|r| r.id == me).and_then(|r| r.team);

    let line = |row: &Score| {
        // Opponents' loadouts stay hidden in team modes.
        let hidden = row.id != me && (mine.is_none() || row.team != mine);
        let supplies = private.iter().find(|r| !hidden && r.id == row.id).copied();
        Line {
            name: row.name.clone(),
            team: row.team,
            weapon: if hidden || row.weapon.is_empty() {
                "-".into()
            } else {
                row.weapon.clone()
            },
            supplies,
            status: status(if row.alive {
                supplies.map(|s| s.hp)
            } else {
                Some(0)
            }),
            kills: row.kills,
            deaths: row.deaths,
            assists: row.assists,
            kd: kd(row.kills, row.deaths),
            damage: damage(row.stats.damage),
            hit: percentage(row.stats.hit, row.stats.fired),
            headshots: percentage(row.stats.headshots, row.stats.frags),
            streak: streak(row.stats.streak),
            ping: ping(row),
            local: row.id == me,
            alive: row.alive,
        }
    };
    let mut blocks = vec![];
    let Some(game) = game else {
        blocks.push(Block::Columns);
        blocks.extend(
            ranked(scores, None)
                .into_iter()
                .map(|r| Block::Line(line(r))),
        );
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
        let rows = ranked(scores, Some(team));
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
    let unassigned = ranked(scores, None);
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
            font_size: FontSize::Px(size),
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

/// A white icon from the shared cache, tinted.
fn glyph(
    parent: &mut ChildSpawnerCommands,
    icon: Icon,
    color: Color,
    pulse: bool,
    image: &mut impl FnMut(Icon) -> Handle<Image>,
) {
    let (w, h) = icon.hud_size();
    let mut node = parent.spawn((
        Node {
            width: px(w),
            height: px(h),
            flex_shrink: 0.,
            ..default()
        },
        ImageNode::new(image(icon)).with_color(color),
    ));
    if pulse {
        node.insert(PulsingFlame);
    }
}

pub(super) fn pulse(time: Res<Time>, mut flames: Query<&mut ImageNode, With<PulsingFlame>>) {
    let alpha = 0.75 + 0.25 * (time.elapsed_secs() * std::f32::consts::TAU).cos();
    for mut flame in &mut flames {
        flame.color = AMBER.with_alpha(alpha);
    }
}

fn draw(
    rows: &mut ChildSpawnerCommands,
    blocks: &[Block],
    image: &mut impl FnMut(Icon) -> Handle<Image>,
) {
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
                    let [hp, status, weapon, columns @ ..] = COLUMNS;
                    let health = line
                        .supplies
                        .filter(|s| line.alive && s.hp > 0)
                        .map_or_else(|| "-".into(), |s| s.hp.to_string());
                    row.spawn(cell(hp.1))
                        .with_child(chip(&health, TEXT_MUTED, 12.));
                    row.spawn(Node {
                        column_gap: px(2),
                        align_items: AlignItems::Center,
                        ..cell(status.1)
                    })
                    .with_child(chip(&line.status.0, line.status.1, 11.));
                    let mut slot = row.spawn(cell(weapon.1));
                    match kill_feed::weapon_icon(&line.weapon) {
                        Some(icon) => {
                            slot.with_children(|c| glyph(c, icon, TEXT_MUTED, false, image));
                        }
                        None => {
                            slot.with_child(chip(&line.weapon, TEXT_MUTED, 11.));
                        }
                    }
                    if let Some(s) = line.supplies.filter(|_| line.alive) {
                        slot.with_children(|c| {
                            for (icon, count) in [Icon::Grenade, Icon::Smoke, Icon::Sensor]
                                .into_iter()
                                .zip(s.utility)
                            {
                                if count > 0 {
                                    glyph(c, icon, TEXT_MUTED, false, image);
                                    c.spawn(chip(&count.to_string(), TEXT_MUTED, 11.));
                                }
                            }
                        });
                    }
                    let (streak, flame) = &line.streak;
                    let cells = [
                        (line.kills.to_string(), stat_color, 13.),
                        (line.deaths.to_string(), stat_color, 13.),
                        (line.assists.to_string(), stat_color, 13.),
                        (line.kd.clone(), stat_color, 12.),
                        (line.damage.clone(), stat_color, 12.),
                        (line.hit.clone(), stat_color, 12.),
                        (line.headshots.clone(), stat_color, 12.),
                        (
                            streak.clone(),
                            if *flame != Flame::None {
                                AMBER
                            } else {
                                stat_color
                            },
                            12.,
                        ),
                        (line.ping.0.clone(), line.ping.1, 12.),
                    ];
                    for ((text, color, size), (label, width)) in cells.into_iter().zip(columns) {
                        let mut slot = row.spawn(Node {
                            column_gap: px(2),
                            align_items: AlignItems::Center,
                            ..cell(width)
                        });
                        slot.with_children(|c| {
                            if label == "STREAK" {
                                if *flame != Flame::None {
                                    glyph(c, Icon::Flame, AMBER, *flame == Flame::Pulsing, image);
                                }
                                c.spawn((chip(&text, color, size), TextLayout::no_wrap()));
                            } else {
                                c.spawn(chip(&text, color, size));
                            }
                        });
                    }
                });
            }
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update(
    (link, watch): (Option<Res<net::Client>>, Res<super::watch::Watch>),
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
    mut icons: Local<IconCache>,
    mut images: ResMut<Assets<Image>>,
) {
    let Ok(mut root_node) = root.single_mut() else {
        return;
    };
    let focused = window.single().map(|w| w.focused).unwrap_or(false);
    let occluded = prefs.open || browser.open || controls.draft.is_some() || !focused;
    let session = link
        .as_ref()
        .filter(|l| l.error.is_none() && !l.retrying() && l.id != 0);
    let replay = watch.scoreboard();
    let visible =
        (session.is_some() || replay.is_some()) && !occluded && prefs.scoreboard_held(&keys);
    root_node.display = if visible {
        Display::Flex
    } else {
        Display::None
    };
    if !visible {
        return;
    }
    let (scores, game, id, map, mode, supplies) = if let Some((header, rows, game)) = replay {
        (
            rows,
            game,
            header.me,
            header.map.clone(),
            header.mode,
            &[][..],
        )
    } else {
        let link = session.unwrap();
        (
            link.scores(),
            link.game(),
            link.id,
            format!("{:?}", link.level),
            GameMode::Deathmatch,
            link.supplies(),
        )
    };
    let heading = format!("/// {}", mode_title(game.map_or(mode, |g| g.mode)));
    let side = summary(game, &map, scores.len());
    let blocks = layout(scores, id, game, supplies);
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
        let key = prefs.label(KeyCode::Tab);
        t.0 = if replay.is_some() || session.is_some_and(|link| link.verified_name().is_some()) {
            format!("Hold {key}  |  Release to hide")
        } else {
            format!("Hold {key}  |  Guest session: join from the lobby for your nickname")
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
        .with_children(|rows| draw(rows, &blocks, &mut |icon| icons.get(icon, &mut images)));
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

    #[test]
    fn ping_uses_the_hud_bands_only_for_reported_latency() {
        let mut player = row(1, None, 0, 0);
        for (ms, tint) in [
            (69, Color::srgb(0.49, 0.77, 0.63)),
            (70, AMBER),
            (139, AMBER),
            (140, Color::srgb(1., 0.36, 0.30)),
        ] {
            player.ping = Some(ms);
            assert_eq!(ping(&player), (ms.to_string(), tint));
        }
        player.ping = None;
        assert_eq!(ping(&player), ("-".into(), TEXT_FAINT));
        player.bot = true;
        assert_eq!(ping(&player), ("BOT".into(), TEXT_FAINT));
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

    /// The first text under `e`, depth first.
    fn first_text(world: &World, e: Entity) -> Option<String> {
        if let Some(text) = world.get::<Text>(e) {
            return Some(text.0.clone());
        }
        world
            .get::<Children>(e)?
            .iter()
            .find_map(|child| first_text(world, child))
    }

    #[test]
    fn health_and_status_come_before_the_weapon_in_header_and_rows() {
        let blocks = layout(&[row(1, None, 2, 0)], 1, None, &[]);
        let mut world = World::new();
        let table = world.spawn(Node::default()).id();
        world
            .commands()
            .entity(table)
            .with_children(|rows| draw(rows, &blocks, &mut |_| Handle::default()));
        world.flush();
        let rows: Vec<Entity> = world.get::<Children>(table).unwrap().to_vec();
        // Each drawn row's cells after the player's name, as text.
        let cells = |row: Entity| -> Vec<Option<String>> {
            let children = world.get::<Children>(row).unwrap();
            children
                .iter()
                .skip(1)
                .map(|c| first_text(&world, c))
                .collect()
        };
        let header = rows
            .iter()
            .map(|&r| cells(r))
            .find(|c| c.first() == Some(&Some("HP".into())))
            .expect("a header row");
        let line = lines(&blocks)[0];
        assert_eq!(
            header[..4],
            [
                Some("HP".into()),
                Some("STATUS".into()),
                Some("WEAPON".into()),
                Some("K".into())
            ],
            "player, HP, status, weapon, then the rest"
        );
        let shown = rows
            .iter()
            .map(|&r| cells(r))
            .find(|c| c.len() == header.len() && c[0] != header[0])
            .expect("the player's row");
        assert_eq!(shown[1].as_deref(), Some(line.status.0.as_str()));
        assert_eq!(shown[2], None, "the weapon shows as its silhouette");
        assert_eq!(shown[3].as_deref(), Some("2"), "kills follow the weapon");
    }

    #[test]
    fn each_stat_reads_the_way_the_issue_asks() {
        // K/D to two places; no deaths divides by one.
        assert_eq!(
            (kd(9, 4), kd(3, 0), kd(-1, 2)),
            ("2.25".into(), "3.00".into(), "-0.50".into())
        );
        // Rounded percentages; nothing fired is 0%.
        assert_eq!(
            (percentage(5, 13), percentage(0, 0), percentage(1, 1)),
            ("38%".into(), "0%".into(), "100%".into())
        );
        // Exact with separators below 10,000, then k to one place, then M to two.
        let shown: Vec<_> = [
            0, 850, 4_250, 9_999, 10_000, 14_280, 125_000, 999_949, 999_960, 1_450_000,
        ]
        .map(damage)
        .into();
        assert_eq!(
            shown,
            [
                "0", "850", "4,250", "9,999", "10.0k", "14.3k", "125.0k", "999.9k", "1.00M",
                "1.45M"
            ]
        );
        // Streaks earn a flame from five and pulses from ten.
        assert_eq!(streak(0), ("0".into(), Flame::None));
        assert_eq!(streak(2), ("2".into(), Flame::None));
        assert_eq!(streak(3), ("3".into(), Flame::None));
        assert_eq!(streak(7), ("7".into(), Flame::Steady));
        assert_eq!(streak(9).1, Flame::Steady);
        assert_eq!(streak(10), ("10".into(), Flame::Pulsing));
    }

    #[test]
    fn a_row_shows_its_weapon_silhouette_and_the_stats_the_server_counted() {
        let mut me = row(1, None, 9, 0);
        me.deaths = 4;
        me.stats = net::Stats {
            damage: 14_280,
            fired: 13,
            hit: 5,
            frags: 9,
            headshots: 3,
            streak: 7,
            best_streak: 11,
        };
        let blocks = layout(&[me], 1, None, &[]);
        let line = lines(&blocks)[0];
        assert_eq!(
            (
                line.kd.as_str(),
                line.damage.as_str(),
                line.hit.as_str(),
                line.headshots.as_str(),
            ),
            ("2.25", "14.3k", "38%", "33%")
        );
        assert_eq!(line.streak, ("7".into(), Flame::Steady));
        // Every rifle any role carries draws as a silhouette; a hidden
        // enemy weapon falls back to its dash.
        assert_eq!(kill_feed::weapon_icon(&line.weapon), Some(Icon::Rifle));
        for role in crate::sim::UnitRole::ALL {
            for rifle in role.rifles() {
                let label = rifle.specs().label;
                use crate::sim::RifleVariant::{SniperBolt, SniperHeavy, Suppressed};
                let icon = if matches!(rifle, SniperBolt | SniperHeavy) {
                    Icon::Sniper
                } else if *rifle == Suppressed {
                    Icon::Suppressed
                } else {
                    Icon::Rifle
                };
                assert_eq!(kill_feed::weapon_icon(label), Some(icon), "{label}");
            }
        }
        assert_eq!(kill_feed::weapon_icon("-"), None);
    }

    #[test]
    fn free_for_all_is_one_table_sorted_by_kills_then_assists() {
        let scores = [row(1, None, 2, 0), row(2, None, 5, 0), row(3, None, 2, 4)];
        let blocks = layout(&scores, 1, None, &[]);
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
        let blocks = layout(&scores, 2, Some(game), &[]);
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
    fn status_boundaries_and_private_rows() {
        for (hp, label) in [
            (0, "DEAD"),
            (1, "CRITICAL"),
            (34, "CRITICAL"),
            (35, "WOUNDED"),
            (69, "WOUNDED"),
            (70, "HEALTHY"),
            (100, "HEALTHY"),
        ] {
            assert_eq!(status(Some(hp)).0, label);
        }
        let private = [net::Supplies {
            id: 2,
            hp: 65,
            utility: [2, 1, 1],
        }];
        for team in [None, Some(Team::Gold), Some(Team::Blue)] {
            let scores = [row(1, team.map(|_| Team::Blue), 2, 0), row(2, team, 1, 0)];
            let blocks = layout(
                &scores,
                1,
                team.map(|_| Match {
                    mode: GameMode::Team,
                    ..default()
                }),
                &private,
            );
            assert_eq!(
                lines(&blocks)[1].supplies.is_some(),
                team == Some(Team::Blue)
            );
        }
    }
}
