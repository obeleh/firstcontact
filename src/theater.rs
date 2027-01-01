//! The Replays menu (#255): the matches saved in `replays/` beside the
//! game, newest first. Each row gives the date, map, mode, length and final
//! score; a file that cannot be played says why instead. It opens from
//! the main menu or the match bar and reads the folder again each time.
//! Up/Down or the mouse pick a row, whose scoreboard shows below the list;
//! Enter or WATCH plays it in the game world, and Esc closes it.
use super::{Controls, browser, demo_view, hud_style, scene, settings, watch};
use crate::client::hud_style::Button;
use crate::net;
use crate::net::Score;
use crate::replay::{self, Replay, ReplayError, Summary};
use bevy::prelude::*;
use std::path::{Path, PathBuf};

/// Rows the list shows at once; older files scroll into view.
const ROWS: usize = 10;

/// One saved file as the menu lists it.
pub struct Entry {
    pub row: String,
    /// The final scoreboard, or why the file cannot be played.
    pub detail: String,
    pub playable: bool,
    pub path: PathBuf,
}

/// `12:05`, or `1:02:05` past an hour.
fn clock(seconds: f32) -> String {
    let s = seconds.max(0.).round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// The match result: the team score, or the leader's kills in deathmatch.
fn result(summary: &Summary) -> String {
    if let Some([gold, blue]) = summary.team_score {
        return format!("GOLD {gold} : {blue} BLUE");
    }
    match leader(&summary.scores) {
        Some(top) => format!("{} won with {}", top.name, kills(top.kills)),
        None => "no score".into(),
    }
}

fn leader(scores: &[Score]) -> Option<&Score> {
    scores
        .iter()
        .max_by_key(|s| (s.kills, std::cmp::Reverse(s.deaths)))
}

fn kills(n: i32) -> String {
    count(n.into(), "kill")
}

fn deaths(n: u32) -> String {
    count(n.into(), "death")
}

fn count(n: i64, what: &str) -> String {
    if n == 1 {
        format!("1 {what}")
    } else {
        format!("{n} {what}s")
    }
}

/// The scoreboard under the list: the recording player's line first, then
/// the best three others.
fn scoreboard(summary: &Summary) -> String {
    let mut lines = vec![];
    let me = summary.scores.iter().find(|s| s.id == summary.header.me);
    if let Some(me) = me {
        lines.push(format!(
            "You ({}): {}, {}",
            me.name,
            kills(me.kills),
            deaths(me.deaths)
        ));
    }
    let mut others: Vec<_> = summary
        .scores
        .iter()
        .filter(|s| s.id != summary.header.me)
        .collect();
    others.sort_by_key(|s| (std::cmp::Reverse(s.kills), s.deaths));
    for s in others.into_iter().take(3) {
        lines.push(format!(
            "{}: {}, {}",
            s.name,
            kills(s.kills),
            deaths(s.deaths)
        ));
    }
    if lines.is_empty() {
        "No scoreboard was recorded.".into()
    } else {
        format!(
            "Recorded with version {}.  {}",
            summary.header.game_version,
            lines.join("   ")
        )
    }
}

/// How the menu lists one file.
pub fn entry(path: &Path, summary: &Result<Summary, ReplayError>) -> Entry {
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    match summary {
        Ok(s) => {
            let (y, mo, d, h, mi, _) = replay::utc(s.header.started);
            Entry {
                row: format!(
                    "{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}  {:<10} {:<17} {:>7}  {}{}",
                    s.header.map,
                    s.mode.label(),
                    clock(s.duration),
                    result(s),
                    if is_demo(path) { "   DEMO" } else { "" }
                ),
                detail: scoreboard(s),
                playable: true,
                path: path.into(),
            }
        }
        Err(e) => Entry {
            row: format!("{name}  (cannot be played)"),
            detail: format!("Cannot play {name}: {e}."),
            playable: false,
            path: path.into(),
        },
    }
}

/// Every file in `dir`, newest first.
pub fn entries(dir: &Path) -> Vec<Entry> {
    let mut found = replay::list(dir);
    found.extend(net::demo::list(dir));
    // Names start with the time recorded, so they sort by age.
    found.sort_by(|(a, _), (b, _)| b.file_name().cmp(&a.file_name()));
    found
        .iter()
        .map(|(path, summary)| entry(path, summary))
        .collect()
}

fn is_demo(path: &Path) -> bool {
    path.extension().is_some_and(|x| x == net::demo::EXTENSION)
}

/// A file opened from the menu, ready to play.
pub(super) enum Chosen {
    Replay(Box<(Replay, crate::sim::Range)>),
    Demo(demo_view::Loaded),
}

#[derive(Resource, Default)]
pub(super) struct Theater {
    pub open: bool,
    /// The menu closed this frame or the last, so the key or click that
    /// closed it must not reach the game.
    pub just_closed: bool,
    entries: Vec<Entry>,
    /// Where the files were looked for.
    folder: Option<PathBuf>,
    highlight: usize,
    /// The first row in view.
    top: usize,
    /// Why the chosen recording could not be watched.
    notice: Option<String>,
}

impl Theater {
    /// Opens on the newest file, reading `dir` again.
    pub fn show(&mut self, dir: Option<PathBuf>) {
        self.entries = dir.as_deref().map(entries).unwrap_or_default();
        self.folder = dir;
        self.open = true;
        self.highlight = 0;
        self.top = 0;
        self.notice = None;
    }

    /// Opens the chosen recording to watch and closes the menu, or says
    /// why it cannot be watched. Online, the match keeps the world.
    pub fn watch(&mut self, online: bool) -> Option<Chosen> {
        let entry = self.entries.get(self.highlight)?;
        let opened = if online {
            Err("Leave the server to watch a recording.".into())
        } else if !entry.playable {
            Err(entry.detail.clone())
        } else if is_demo(&entry.path) {
            demo_view::load(&entry.path).map(Chosen::Demo)
        } else {
            Replay::open(&entry.path)
                .map_err(|e| format!("Cannot play this recording: {e}."))
                .and_then(|replay| watch::world(&replay, &entry.path).map(|world| (replay, world)))
                .map(|opened| Chosen::Replay(Box::new(opened)))
        };
        match opened {
            Ok(chosen) => {
                self.close();
                Some(chosen)
            }
            Err(why) => {
                self.notice = Some(why);
                None
            }
        }
    }

    /// Highlights the newest demo. False when there is none.
    pub fn choose_newest_demo(&mut self) -> bool {
        let found = self.entries.iter().position(|e| is_demo(&e.path));
        self.step(found.unwrap_or(0) as isize);
        found.is_some()
    }

    fn close(&mut self) {
        self.open = false;
        self.just_closed = true;
    }

    /// Moves the highlight by `step` rows, keeping it in view.
    pub fn step(&mut self, step: isize) {
        let n = self.entries.len();
        if n == 0 {
            return;
        }
        self.highlight = self.highlight.saturating_add_signed(step).min(n - 1);
        self.notice = None;
        if self.highlight < self.top {
            self.top = self.highlight;
        } else if self.highlight >= self.top + ROWS {
            self.top = self.highlight + 1 - ROWS;
        }
    }

    /// The rows in view, as (index, entry).
    fn visible(&self) -> impl Iterator<Item = (usize, &Entry)> {
        self.entries.iter().enumerate().skip(self.top).take(ROWS)
    }
}

#[derive(Component)]
pub(super) struct Root;
#[derive(Component)]
pub(super) struct DetailText;
#[derive(Component)]
pub(super) struct FooterText;
/// A list line; it shows whichever entry is at `top + slot`.
#[derive(Component)]
pub(super) struct Slot(usize);
#[derive(Component)]
pub(super) struct Close;
#[derive(Component)]
pub(super) struct WatchButton;
/// A button elsewhere, as in the match bar, that opens the menu.
#[derive(Component)]
pub(super) struct OpenReplays;

const ROW_FILL: Color = Color::srgba(0.08, 0.11, 0.10, 0.96);
const ROW_LIT: Color = Color::srgba(0.20, 0.32, 0.26, 0.98);
const WARNING: u32 = 0xffae53;

fn label(text: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    )
}

/// A button that opens the replay list, for other panels.
pub(super) fn open_button() -> impl Bundle {
    (
        Button,
        OpenReplays,
        Node {
            padding: UiRect::axes(px(14), px(8)),
            border: UiRect::all(px(1.5)),
            ..default()
        },
        BackgroundColor(ROW_FILL),
        BorderColor::all(hud_style::BORDER_NORMAL),
        children![label("REPLAYS", 13., Color::WHITE)],
    )
}

pub(super) fn setup(mut commands: Commands) {
    commands
        .spawn((
            Root,
            GlobalZIndex(46),
            Node {
                position_type: PositionType::Absolute,
                top: px(90),
                left: percent(50.),
                margin: UiRect::left(px(-360)),
                width: px(720),
                padding: UiRect::all(px(16)),
                flex_direction: FlexDirection::Column,
                row_gap: px(6),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.035, 0.03, 0.94)),
            hud_style::panel_outline(hud_style::BORDER_NORMAL),
        ))
        .with_children(|root| {
            root.spawn(label("REPLAYS", 16., scene::color(0xffae53)));
            for slot in 0..ROWS {
                root.spawn((
                    Button,
                    Slot(slot),
                    Node {
                        padding: UiRect::axes(px(10), px(4)),
                        display: Display::None,
                        ..default()
                    },
                    BackgroundColor(ROW_FILL),
                    children![label("", 13., Color::WHITE)],
                ));
            }
            root.spawn((
                DetailText,
                Node {
                    margin: UiRect::top(px(4)),
                    ..default()
                },
                label("", 13., scene::color(hud_style::TEXT_PRIMARY)),
            ));
            root.spawn(Node {
                column_gap: px(8),
                margin: UiRect::top(px(4)),
                ..default()
            })
            .with_children(|buttons| {
                buttons.spawn((
                    Button,
                    WatchButton,
                    Node {
                        padding: UiRect::axes(px(14), px(8)),
                        border: UiRect::all(px(1.5)),
                        ..default()
                    },
                    BackgroundColor(ROW_FILL),
                    BorderColor::all(hud_style::BORDER_NORMAL),
                    children![label("WATCH (Enter)", 13., Color::WHITE)],
                ));
                buttons.spawn((
                    Button,
                    Close,
                    Node {
                        padding: UiRect::axes(px(14), px(8)),
                        border: UiRect::all(px(1.5)),
                        ..default()
                    },
                    BackgroundColor(ROW_FILL),
                    BorderColor::all(hud_style::BORDER_NORMAL),
                    children![label("CLOSE (Esc)", 13., Color::WHITE)],
                ));
            });
            root.spawn((
                FooterText,
                label("", 12., scene::color(hud_style::TEXT_SECONDARY)),
            ));
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update(
    mut theater: ResMut<Theater>,
    prefs: Res<settings::Settings>,
    browser: Res<browser::Browser>,
    controls: Res<Controls>,
    link: Option<Res<net::Client>>,
    (mut watch, mut demo): (ResMut<watch::Watch>, ResMut<demo_view::DemoView>),
    keys: Res<ButtonInput<KeyCode>>,
    mut root: Single<&mut Node, (With<Root>, Without<Slot>)>,
    mut texts: ParamSet<(
        Single<&mut Text, With<DetailText>>,
        Single<&mut Text, With<FooterText>>,
        Query<(&mut Text, &mut TextColor)>,
    )>,
    clicked: Query<&Slot, Added<hud_style::Pressed>>,
    closers: Query<(), (Added<hud_style::Pressed>, With<Close>)>,
    watchers: Query<(), (Added<hud_style::Pressed>, With<WatchButton>)>,
    openers: Query<(), (Added<hud_style::Pressed>, With<OpenReplays>)>,
    mut slots: Query<(&Slot, &mut Node, &mut BackgroundColor, &Children)>,
) {
    let was_open = theater.open;
    theater.just_closed = false;
    let occluded = prefs.open
        || browser.open
        || controls.feedback
        || controls.draft.is_some()
        || controls.console.is_some();
    if occluded {
        if theater.open {
            theater.close();
        }
    } else if !theater.open {
        if !openers.is_empty() {
            theater.show(settings::replays_dir());
        }
    } else if keys.just_pressed(KeyCode::Escape) || !closers.is_empty() {
        theater.close();
    } else if keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) || !watchers.is_empty()
    {
        match theater.watch(link.is_some()) {
            Some(Chosen::Replay(replay)) => watch.request = Some(*replay),
            Some(Chosen::Demo(loaded)) => demo.request = Some(loaded),
            None => (),
        }
    } else {
        if keys.just_pressed(KeyCode::ArrowUp) {
            theater.step(-1);
        } else if keys.just_pressed(KeyCode::ArrowDown) {
            theater.step(1);
        } else if keys.just_pressed(KeyCode::PageUp) {
            theater.step(-(ROWS as isize));
        } else if keys.just_pressed(KeyCode::PageDown) {
            theater.step(ROWS as isize);
        }
        for slot in &clicked {
            if theater.top + slot.0 < theater.entries.len() {
                theater.highlight = theater.top + slot.0;
            }
        }
    }
    root.display = if theater.open {
        Display::Flex
    } else {
        Display::None
    };
    if !theater.open || (was_open && !theater.is_changed()) {
        return;
    }
    let shown: Vec<(usize, String, bool)> = theater
        .visible()
        .map(|(i, e)| (i, e.row.clone(), e.playable))
        .collect();
    for (slot, mut node, mut fill, children) in &mut slots {
        let line = shown.get(slot.0);
        node.display = if line.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        let Some((index, row, playable)) = line else {
            continue;
        };
        fill.0 = if *index == theater.highlight {
            ROW_LIT
        } else {
            ROW_FILL
        };
        if let Ok((mut text, mut color)) = texts.p2().get_mut(children[0]) {
            text.0.clone_from(row);
            color.0 = if *playable {
                Color::WHITE
            } else {
                scene::color(WARNING)
            };
        }
    }
    let (detail, footer) = match (theater.entries.get(theater.highlight), &theater.folder) {
        (Some(e), _) => (
            theater.notice.clone().unwrap_or_else(|| e.detail.clone()),
            format!(
                "{} of {} recordings. Up/Down or the mouse to choose, Enter to watch, \
                 Esc to close.",
                theater.highlight + 1,
                theater.entries.len()
            ),
        ),
        (None, Some(dir)) => (
            format!("No recordings in {}.", dir.display()),
            "In an online match, press F9 to record a replay or F10 to record a demo of \
             your own game. Esc to close."
                .into(),
        ),
        (None, None) => (
            "The game cannot find its folder, so it has no replays folder.".into(),
            "Esc to close.".into(),
        ),
    };
    texts.p0().0 = detail;
    texts.p1().0 = footer;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::GameMode;
    use crate::replay::{Frame, Header, Recorder};
    use bevy::prelude::default;

    fn scratch() -> PathBuf {
        std::env::temp_dir().join(format!("fc-theater-{}", getrandom::u64().unwrap()))
    }

    fn record(dir: &Path, started: u64, mode: GameMode, scores: Vec<Score>, ticks: u64) {
        let mut rec = Recorder::create(
            dir,
            Header {
                game_version: "0.119.0".into(),
                map: "Embassy".into(),
                mode,
                started,
                me: 7,
            },
        )
        .unwrap();
        for tick in 0..ticks {
            rec.record(Frame {
                tick: 1000 + tick,
                scores: (tick == 0).then(|| scores.clone()),
                ..default()
            })
            .unwrap();
        }
        rec.finish().unwrap();
    }

    fn score(id: u64, name: &str, kills: i32, deaths: u32) -> Score {
        Score {
            id,
            name: name.into(),
            kills,
            deaths,
            ..default()
        }
    }

    #[test]
    fn lists_newest_first_with_date_map_mode_length_and_score_and_warns_on_bad_files() {
        let dir = scratch();
        std::fs::create_dir_all(&dir).unwrap();
        // 2026-12-23 22:41:05 UTC, one minute fifteen of play.
        record(
            &dir,
            1_798_065_665,
            GameMode::Deathmatch,
            vec![
                score(7, "Sjuul", 3, 2),
                score(9, "Ana", 6, 1),
                score(4, "Bot", 1, 1),
            ],
            64 * 75,
        );
        record(&dir, 1_798_000_000, GameMode::Deathmatch, vec![], 64);
        std::fs::write(dir.join("20990101_00-00-00_x_Team_Range.replay"), b"junk").unwrap();
        let list = entries(&dir);
        assert_eq!(list.len(), 3);
        // The damaged file sorts newest by name and says why it cannot play.
        assert!(!list[0].playable);
        assert!(list[0].row.contains("cannot be played"), "{}", list[0].row);
        assert!(
            list[0].detail.contains("not a First Contact replay"),
            "{}",
            list[0].detail
        );
        let match_row = &list[1];
        assert!(match_row.playable);
        for part in [
            "2026-12-23 22:41",
            "Embassy",
            "Deathmatch",
            "1:15",
            "Ana won with 6 kills",
        ] {
            assert!(
                match_row.row.contains(part),
                "{part:?} missing from {}",
                match_row.row
            );
        }
        assert!(
            match_row.detail.ends_with(
                "You (Sjuul): 3 kills, 2 deaths   Ana: 6 kills, 1 death   Bot: 1 kill, 1 death"
            ),
            "{}",
            match_row.detail
        );
        assert!(list[2].row.contains("no score"));
        assert!(list[2].detail.contains("No scoreboard"));

        // Enter on a damaged file, or while online, explains instead.
        let mut theater = Theater {
            entries: list,
            open: true,
            ..default()
        };
        assert!(theater.watch(false).is_none());
        assert_eq!(
            theater.notice.as_deref(),
            Some(theater.entries[0].detail.as_str())
        );
        theater.step(1);
        assert!(theater.notice.is_none());
        assert!(theater.watch(true).is_none());
        assert_eq!(
            theater.notice.as_deref(),
            Some("Leave the server to watch a recording.")
        );
        assert!(theater.open);
        // Offline it hands over the opened recording and closes.
        let Some(Chosen::Replay(opened)) = theater.watch(false) else {
            panic!("the recording opens");
        };
        let (replay, world) = *opened;
        assert_eq!(replay.header.map, "Embassy");
        assert_eq!(world.3, crate::sim::Level::Embassy);
        assert!(!theater.open && theater.just_closed);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_highlight_scrolls_the_list_and_stays_in_range() {
        let mut theater = Theater {
            entries: (0..25)
                .map(|i| Entry {
                    row: i.to_string(),
                    detail: String::new(),
                    playable: true,
                    path: PathBuf::new(),
                })
                .collect(),
            open: true,
            ..default()
        };
        theater.step(-1);
        assert_eq!((theater.highlight, theater.top), (0, 0));
        theater.step(12);
        assert_eq!((theater.highlight, theater.top), (12, 3));
        assert_eq!(theater.visible().last().unwrap().0, 12);
        theater.step(100);
        assert_eq!((theater.highlight, theater.top), (24, 15));
        theater.step(-20);
        assert_eq!((theater.highlight, theater.top), (4, 4));
        assert_eq!(clock(75.), "1:15");
        assert_eq!(clock(3725.), "1:02:05");
    }
}
