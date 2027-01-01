//! Discovery runs off the render thread. A successful selection hands the live
//! connection to the same prediction code as a direct --connect launch.
use super::{Controls, Player, Range, host::type_text, hud_style, muzzle_flash, net};
use crate::client::hud_style::Button;
use crate::net::hosting;
use bevy::{input::keyboard::KeyboardInput, prelude::*, text::LineBreak, window::CursorOptions};
use serde::Deserialize;
use std::{
    io,
    net::{TcpStream, ToSocketAddrs},
    sync::{Mutex, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
const DIRECTORY: &str = "https://firstcontact.kubemaster.com/v1/servers";

#[derive(Deserialize)]
struct Listing {
    servers: Vec<Server>,
}
#[derive(Deserialize)]
struct Server {
    name: String,
    address: String,
    players: u8,
    capacity: u8,
    /// TCP handshake round trip, measured locally rather than supplied by the directory.
    #[serde(skip)]
    ping_ms: Option<u32>,
    /// Set for a game a player hosts on this network.
    #[serde(skip)]
    lan: Option<Lan>,
}

#[derive(Clone, Debug)]
struct Lan {
    mode: net::GameMode,
    map: String,
    password: bool,
    /// Runs the same version of the game.
    joinable: bool,
}

impl From<hosting::Found> for Server {
    fn from(found: hosting::Found) -> Self {
        let lan = Some(Lan {
            mode: found.listing.mode,
            map: found.listing.map.clone(),
            password: found.listing.password,
            joinable: found.joinable(),
        });
        Self {
            name: found.listing.name,
            address: found.address,
            players: found.listing.players,
            capacity: found.listing.capacity,
            ping_ms: None,
            lan,
        }
    }
}

/// Games on this network, then the online ones. One list still shows when
/// the other cannot be had.
fn search() -> io::Result<Vec<Server>> {
    let online = thread::spawn(discover);
    let mut servers: Vec<Server> = hosting::find(None)
        .unwrap_or_default()
        .into_iter()
        .map(Server::from)
        .collect();
    match online.join() {
        Ok(Ok(more)) => servers.extend(more),
        _ if servers.is_empty() => return Err(io::Error::other("Directory unavailable")),
        _ => {}
    }
    Ok(servers)
}

fn discover() -> io::Result<Vec<Server>> {
    let response = crate::update::curl()
        .args(["--max-time", "8", "--max-filesize", "65536", DIRECTORY])
        .output()?;
    if !response.status.success() {
        return Err(io::Error::other("Directory unavailable"));
    }
    let mut list = serde_json::from_slice::<Listing>(&response.stdout)?.servers;
    list.retain(|s| {
        s.capacity > 0
            && s.players <= s.capacity
            && s.name.len() <= 64
            && !s.name.chars().any(char::is_control)
            && s.address.len() < 256
            && s.address.rsplit_once(':').is_some_and(|(host, port)| {
                !host.is_empty()
                    && host
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c))
                    && port.parse::<u16>().is_ok_and(|p| p != 0)
            })
    });
    Ok(list)
}

/// A TCP handshake measures the network path without joining a game.
/// DNS resolution and any application-level handshake are outside the timing.
fn server_ping(address: &str) -> Option<u32> {
    let addresses = address.to_socket_addrs().ok()?;
    let deadline = Instant::now() + Duration::from_secs(1);
    for address in addresses {
        let start = Instant::now();
        let remaining = deadline.saturating_duration_since(start);
        if remaining.is_zero() {
            break;
        }
        if TcpStream::connect_timeout(&address, remaining).is_ok() {
            return Some(start.elapsed().as_millis().max(1) as u32);
        }
    }
    None
}

type PingResults = Mutex<mpsc::Receiver<(usize, Option<u32>)>>;

/// Return the list immediately, then measure up to eight servers concurrently.
fn measure_pings(servers: &[Server]) -> PingResults {
    let addresses: Vec<_> = servers
        .iter()
        .map(|server| server.address.clone())
        .collect();
    let (send, receive) = mpsc::channel();
    let workers = addresses.len().min(8);
    for worker in 0..workers {
        let send = send.clone();
        let jobs: Vec<_> = addresses
            .iter()
            .enumerate()
            .skip(worker)
            .step_by(workers)
            .map(|(index, address)| (index, address.clone()))
            .collect();
        thread::spawn(move || {
            for (index, address) in jobs {
                if send.send((index, server_ping(&address))).is_err() {
                    break;
                }
            }
        });
    }
    Mutex::new(receive)
}

/// What the player is typing: a join code, or the password of a server.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Entry {
    Code,
    Password(String),
}

#[derive(Resource, Default)]
pub(super) struct Browser {
    entry: Option<Entry>,
    typed: String,
    /// Where the running join goes, to ask for its password.
    target: String,
    pub open: bool,
    latency: u64,
    servers: Vec<Server>,
    selected: usize,
    lookup: Option<JoinHandle<io::Result<Vec<Server>>>>,
    pings: Option<PingResults>,
    joining: Option<JoinHandle<io::Result<net::Client>>>,
    status: String,
    progress: std::sync::Arc<std::sync::Mutex<Option<net::Progress>>>,
}
impl Browser {
    pub fn new(open: bool, latency: u64) -> Self {
        let mut browser = Self {
            latency,
            ..default()
        };
        if open {
            browser.refresh()
        }
        browser
    }
    pub(super) fn refresh(&mut self) {
        self.open = true;
        self.entry = None;
        self.typed.clear();
        self.selected = 0;
        self.servers.clear();
        self.pings = None;
        self.status = "Looking for servers…".into();
        self.lookup = Some(thread::spawn(search));
    }

    fn ask(&mut self, entry: Entry, why: &str) {
        self.typed.clear();
        self.entry = Some(entry);
        self.status = why.into();
    }

    /// Joins `address`, or the game with a code when there is none.
    fn join(&mut self, address: Option<String>, secret: Option<String>) {
        let latency = self.latency;
        self.status = "Joining...".into();
        self.target = address.clone().unwrap_or_default();
        self.progress = default();
        let progress = self.progress.clone();
        self.joining = Some(thread::spawn(move || {
            let address = match (address, &secret) {
                (Some(address), _) => address,
                (None, Some(code)) => {
                    let found = hosting::find(Some(code))?;
                    let game = found.into_iter().next().ok_or_else(|| {
                        io::Error::other("No private game on this network matches that password.")
                    })?;
                    if !game.joinable() {
                        return Err(io::Error::other(OTHER_VERSION));
                    }
                    game.address
                }
                (None, None) => return Err(io::Error::other("No server to join.")),
            };
            let mut client = net::Client::join_held(&address, latency, secret, |p| {
                *progress.lock().unwrap_or_else(|e| e.into_inner()) = Some(p);
            })?;
            if let Some(name) = net::saved_nickname() {
                let _ = client.identify(format!("name:{name}"));
            }
            Ok(client)
        }));
    }

    /// Submits what was typed.
    fn submit(&mut self) {
        match self.entry.take() {
            Some(Entry::Code) => match hosting::read_code(&std::mem::take(&mut self.typed)) {
                Some(code) => self.join(None, Some(code)),
                None => self.ask(Entry::Code, "The invite password has 8 letters and digits."),
            },
            Some(Entry::Password(address)) => {
                let word = std::mem::take(&mut self.typed);
                self.join(Some(address), Some(word));
            }
            None => {}
        }
    }
}
const OTHER_VERSION: &str = "That game runs another version. Update both games.";

#[derive(Component)]
pub(super) struct ServerPanel;
#[derive(Component)]
pub(super) struct Card;
#[derive(Component)]
pub(super) struct List;
#[derive(Component)]
pub(super) struct Join;
#[derive(Component)]
pub(super) struct Disconnect;
#[derive(Component)]
pub(super) struct FooterHint;

#[derive(Component)]
pub(super) struct Status;

#[derive(Component)]
pub(super) struct PasswordPanel;
#[derive(Component)]
pub(super) struct PasswordText;
#[derive(Component)]
pub(super) struct PasswordSubmit;
#[derive(Component)]
pub(super) struct PasswordCancel;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ServerRow {
    index: usize,
    selected: bool,
    private: bool,
    cells: [String; 6],
}

const HEADERS: [&str; 6] = ["LOCK", "SERVER", "PLAYERS", "PING", "STATUS", "ADDRESS"];
const COLUMN_WIDTHS: [f32; 6] = [6., 30., 9., 9., 15., 31.];

#[derive(Component)]
pub(super) struct ServerIndex(usize);

const TABLE_HEADER: Color = Color::srgb(0.10, 0.15, 0.13);
const TABLE_STRIPE: Color = Color::srgb(0.055, 0.085, 0.075);
const TABLE_SELECTED: Color = Color::srgb(0.17, 0.22, 0.18);
const TABLE_MUTED: Color = Color::srgb(0.56, 0.68, 0.62);

fn server_background(index: usize, selected: bool, hovered: bool) -> Color {
    if selected {
        TABLE_SELECTED
    } else if hovered {
        Color::srgb(0.10, 0.17, 0.14)
    } else if index.is_multiple_of(2) {
        TABLE_STRIPE
    } else {
        hud_style::MENU_PANEL
    }
}

fn table_row(
    parent: &mut ChildSpawnerCommands,
    cells: [&str; 6],
    font: f32,
    server: Option<(usize, bool)>,
    private: bool,
) {
    let selected = server.is_some_and(|(_, selected)| selected);
    let background = server.map_or(TABLE_HEADER, |(index, selected)| {
        server_background(index, selected, false)
    });
    let mut row = parent.spawn((
        Node {
            width: percent(100),
            min_height: px(font * 2.2),
            padding: UiRect::axes(px(10), px(if font > 12. { 6. } else { 3. })),
            align_items: AlignItems::Center,
            border: UiRect::left(px(3)),
            ..default()
        },
        BackgroundColor(background),
        BorderColor::all(if selected {
            hud_style::MENU_TITLE
        } else {
            Color::NONE
        }),
    ));
    if let Some((index, _)) = server {
        row.insert((Button, ServerIndex(index)));
    }
    row.with_children(|row| {
        for (index, (value, width)) in cells.into_iter().zip(COLUMN_WIDTHS).enumerate() {
            let color = match (server, index) {
                (None, _) => TABLE_MUTED,
                (Some(_), 3) => value
                    .strip_suffix(" ms")
                    .and_then(|ms| ms.parse().ok())
                    .map_or(TABLE_MUTED, hud_style::ping_color),
                (Some(_), 4) => match value {
                    "OPEN" | "LAN" | "CONNECTED" => Color::srgb(0.48, 0.82, 0.62),
                    "FULL" | "LAN · MISMATCH" => Color::srgb(0.98, 0.49, 0.43),
                    _ => hud_style::MENU_TITLE,
                },
                (Some(_), 5) => TABLE_MUTED,
                (Some(_), 1) if selected => hud_style::MENU_TITLE,
                _ => hud_style::MENU_TEXT,
            };
            let mut cell = row.spawn(Node {
                width: percent(width),
                min_width: px(0),
                flex_shrink: 0.,
                padding: UiRect::right(px(6)),
                overflow: Overflow::clip_x(),
                overflow_clip_margin: OverflowClipMargin::content_box(),
                ..default()
            });
            if index == 0 && server.is_some() {
                if private {
                    cell.with_children(lock_icon);
                }
                continue;
            }
            cell.with_child((
                Text::new(value),
                TextFont {
                    font_size: FontSize::Px(if server.is_none() { font - 1. } else { font }),
                    ..default()
                },
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
                TextColor(color),
            ));
        }
    });
}

fn lock_icon(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn(Node {
            width: px(14),
            height: px(16),
            ..default()
        })
        .with_children(|lock| {
            lock.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(3),
                    top: px(0),
                    width: px(8),
                    height: px(10),
                    border: UiRect::all(px(2)),
                    border_radius: BorderRadius::all(px(3)),
                    ..default()
                },
                BorderColor::all(hud_style::MENU_TITLE),
            ));
            lock.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: px(7),
                    width: px(14),
                    height: px(9),
                    border_radius: BorderRadius::all(px(2)),
                    ..default()
                },
                BackgroundColor(hud_style::MENU_TITLE),
            ));
        });
}

fn browser_layout(width: f32, height: f32) -> (f32, f32, f32) {
    if width < 860. || height < 460. {
        (12., 6., 11.)
    } else {
        (24., 14., 15.)
    }
}

pub(super) fn setup(mut commands: Commands) {
    commands
        .spawn((
            ServerPanel,
            GlobalZIndex(20),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            },
            BackgroundColor(super::settings::pal::BACKDROP),
        ))
        .with_children(|root| {
            root.spawn((
                Card,
                Node {
                    width: px(1160),
                    max_width: percent(95),
                    padding: UiRect::all(px(28)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(18),
                    ..default()
                },
                BackgroundColor(hud_style::MENU_PANEL),
                hud_style::panel_outline(hud_style::BORDER_NORMAL),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new("SERVER BROWSER"),
                    TextFont {
                        font_size: FontSize::Px(22.),
                        ..default()
                    },
                    TextColor(hud_style::MENU_TITLE),
                ));
                panel.spawn((
                    List,
                    Node {
                        width: percent(100),
                        flex_direction: FlexDirection::Column,
                        border: UiRect::all(px(1)),
                        ..default()
                    },
                    BorderColor::all(hud_style::BORDER_NORMAL),
                ));
                panel.spawn((
                    Status,
                    Node {
                        display: Display::None,
                        ..default()
                    },
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(15.),
                        ..default()
                    },
                    TextColor(hud_style::MENU_TEXT),
                ));
                panel
                    .spawn((
                        Join,
                        Button,
                        Node {
                            padding: UiRect::axes(px(18), px(12)),
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                    ))
                    .with_children(|button| {
                        button.spawn((
                            Text::new("JOIN AS GUEST    /    ENTER"),
                            TextFont {
                                font_size: FontSize::Px(16.),
                                ..default()
                            },
                            TextColor(Color::BLACK),
                        ));
                    });
                panel
                    .spawn((
                        Disconnect,
                        Button,
                        Node {
                            display: Display::None,
                            padding: UiRect::axes(px(18), px(10)),
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.45, 0.16, 0.15)),
                    ))
                    .with_children(|button| {
                        button.spawn((
                            Text::new("DISCONNECT TO LOBBY    /    D"),
                            TextFont {
                                font_size: FontSize::Px(15.),
                                ..default()
                            },
                            TextColor(Color::srgb(0.98, 0.90, 0.88)),
                        ));
                    });
                panel.spawn((
                    FooterHint,
                    Text::new("Up / Down   Select       R   Refresh       Esc   Close"),
                    TextFont {
                        font_size: FontSize::Px(15.),
                        ..default()
                    },
                    TextColor(hud_style::MENU_TEXT),
                ));
            });
            root.spawn((
                PasswordPanel,
                Node {
                    display: Display::None,
                    width: px(470),
                    max_width: percent(95),
                    padding: UiRect::all(px(24)),
                    row_gap: px(14),
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
                BackgroundColor(hud_style::MENU_PANEL),
                hud_style::panel_outline(hud_style::BORDER_NORMAL),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new("PRIVATE GAME"),
                    TextFont {
                        font_size: FontSize::Px(22.),
                        ..default()
                    },
                    TextColor(hud_style::MENU_TITLE),
                ));
                panel.spawn((
                    PasswordText,
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(16.),
                        ..default()
                    },
                    TextColor(hud_style::MENU_TEXT),
                    Node {
                        padding: UiRect::all(px(12)),
                        border: UiRect::all(px(1)),
                        ..default()
                    },
                    BorderColor::all(hud_style::BORDER_NORMAL),
                    BackgroundColor(TABLE_HEADER),
                ));
                panel
                    .spawn(Node {
                        column_gap: px(8),
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            PasswordSubmit,
                            Button,
                            Node {
                                flex_grow: 1.,
                                padding: UiRect::all(px(12)),
                                justify_content: JustifyContent::Center,
                                ..default()
                            },
                            BackgroundColor(hud_style::MENU_TITLE),
                        ))
                        .with_child((
                            Text::new("JOIN  /  ENTER"),
                            TextFont {
                                font_size: FontSize::Px(14.),
                                ..default()
                            },
                            TextColor(Color::BLACK),
                        ));
                        row.spawn((
                            PasswordCancel,
                            Button,
                            Node {
                                flex_grow: 1.,
                                padding: UiRect::all(px(12)),
                                justify_content: JustifyContent::Center,
                                ..default()
                            },
                            BackgroundColor(hud_style::MENU_BUTTON),
                        ))
                        .with_child((
                            Text::new("CANCEL  /  ESC"),
                            TextFont {
                                font_size: FontSize::Px(14.),
                                ..default()
                            },
                            TextColor(hud_style::MENU_TEXT),
                        ));
                    });
            });
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn browse(
    prefs: Res<super::settings::Settings>,
    mut commands: Commands,
    mut b: ResMut<Browser>,
    (keys, mut keyboard): (Res<ButtonInput<KeyCode>>, MessageReader<KeyboardInput>),
    window: Single<&Window>,
    mut layout_nodes: Query<
        (
            &mut Node,
            Option<&ServerPanel>,
            Option<&Card>,
            Option<&PasswordPanel>,
        ),
        (
            Or<(With<ServerPanel>, With<Card>, With<PasswordPanel>)>,
            Without<Disconnect>,
        ),
    >,
    (
        list,
        mut shown,
        mut text,
        mut row_buttons,
        mut password_text,
        password_submit,
        password_cancel,
    ): (
        Single<Entity, With<List>>,
        Local<Option<(f32, Vec<ServerRow>)>>,
        Single<
            (&mut Text, &mut TextFont, &mut Node),
            (
                With<Status>,
                Without<FooterHint>,
                Without<ServerPanel>,
                Without<Card>,
                Without<Disconnect>,
                Without<PasswordPanel>,
                Without<PasswordText>,
            ),
        >,
        Query<
            (&ServerIndex, hud_style::PointerState, &mut BackgroundColor),
            (Without<Join>, Without<Disconnect>),
        >,
        Single<&mut Text, (With<PasswordText>, Without<Status>, Without<FooterHint>)>,
        Single<hud_style::PointerState, With<PasswordSubmit>>,
        Single<hud_style::PointerState, With<PasswordCancel>>,
    ),
    mut hint: Single<&mut Text, (With<FooterHint>, Without<Status>, Without<PasswordText>)>,
    mut join: Single<
        (hud_style::PointerState, &mut BackgroundColor),
        (With<Join>, Without<Disconnect>),
    >,
    mut disconnect: Single<
        (hud_style::PointerState, &mut Node, &mut BackgroundColor),
        (
            With<Disconnect>,
            Without<Join>,
            Without<ServerPanel>,
            Without<Card>,
            Without<PasswordPanel>,
        ),
    >,
    mut c: ResMut<Controls>,
    mut cursor: Single<&mut CursorOptions>,
    mut p: ResMut<Player>,
    mut map: ResMut<Range>,
    mut flashes: ResMut<muzzle_flash::MuzzleFlashes>,
    link: Option<Res<net::Client>>,
) {
    use KeyCode::*;
    let set_panel = |nodes: &mut Query<
        (
            &mut Node,
            Option<&ServerPanel>,
            Option<&Card>,
            Option<&PasswordPanel>,
        ),
        (
            Or<(With<ServerPanel>, With<Card>, With<PasswordPanel>)>,
            Without<Disconnect>,
        ),
    >,
                     display: Display| {
        for (mut node, panel_tag, _, _) in nodes.iter_mut() {
            if panel_tag.is_some() {
                node.display = display;
            }
        }
    };
    if prefs.open || c.feedback {
        return;
    }
    // Unexpected disconnect or server shutdown: return cleanly to the in-game lobby
    // with the failure reason and refresh the server list (#67).
    // Keep the session while a map download is recovering automatically.
    if let Some(err) = link
        .as_ref()
        .filter(|l| l.map_switching().is_none())
        .and_then(|l| l.error.as_deref())
    {
        let reason = err.to_owned();
        commands.remove_resource::<net::Client>();
        commands.insert_resource(super::frag::Grenades::default());
        flashes.clear_all_remotes();
        flashes.clear_local();
        *c = default();
        p.jog = false;
        super::release_cursor(&mut cursor);
        b.joining = None;
        b.refresh();
        b.status = format!("Disconnected: {reason}. Select a server or press R to retry.");
        set_panel(&mut layout_nodes, Display::Flex);
        return;
    }
    set_panel(
        &mut layout_nodes,
        if b.open { Display::Flex } else { Display::None },
    );
    if !b.open {
        keyboard.clear();
        return;
    }
    // While typing, letters are not shortcuts and Escape only stops it.
    let mut typing = b.entry.is_some();
    if typing {
        let limit = match b.entry {
            // Room for the dash and spaces of a code read out in groups.
            Some(Entry::Code) => hosting::CODE_LENGTH + 4,
            _ => hosting::PASSWORD_LIMIT,
        };
        let enter = type_text(&mut b.typed, limit, |c| !c.is_control(), &mut keyboard);
        if enter || password_submit.just_pressed() {
            if !b.typed.is_empty() {
                b.submit();
            }
        } else if keys.just_pressed(Escape) || password_cancel.just_pressed() {
            b.entry = None;
            b.typed.clear();
            b.status.clear();
        }
    } else {
        keyboard.clear();
    }
    let (pad, gap, list_font) = browser_layout(window.width(), window.height());
    for (mut node, _, card_tag, _) in layout_nodes.iter_mut() {
        if card_tag.is_some() {
            node.padding = UiRect::all(px(pad));
            node.row_gap = px(gap);
        }
    }
    text.1.font_size = FontSize::Px(list_font);
    if b.joining.is_some() {
        let progress = *b.progress.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(progress) = progress {
            b.status = format!("Joining: {}", progress.label());
        }
    }
    if !typing && keys.just_pressed(Escape) && (link.is_some() || !map.0.is_empty()) {
        b.open = false;
        b.joining = None;
        b.lookup = None;
        b.pings = None;
        set_panel(&mut layout_nodes, Display::None);
        return;
    }
    if b.lookup.as_ref().is_some_and(|job| job.is_finished()) {
        match b.lookup.take().unwrap().join() {
            Ok(Ok(servers)) => {
                b.pings = Some(measure_pings(&servers));
                b.servers = servers;
                if b.servers.is_empty() {
                    b.status = "No live servers. Press R to retry.".into();
                } else if b.status == "Looking for servers…" {
                    b.status.clear();
                }
            }
            _ => b.status = "Server list unavailable. Press R to retry.".into(),
        }
    }
    if let Some(pings) = &b.pings {
        let updates: Vec<_> = pings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .try_iter()
            .collect();
        for (index, ping) in updates {
            if let Some(server) = b.servers.get_mut(index) {
                server.ping_ms = ping;
            }
        }
    }
    if b.joining.as_ref().is_some_and(|job| job.is_finished()) {
        match b.joining.take().unwrap().join() {
            Ok(Ok(session)) => {
                (*map, *p) = session.world();
                commands.insert_resource(session);
                *c = default();
                b.open = false;
                set_panel(&mut layout_nodes, Display::None);
                return;
            }
            // Surface the underlying message — a revision mismatch tells
            // the player to update, which they cannot do if the UI just
            // says "retry".
            Ok(Err(err)) => {
                let why = err.to_string();
                if err.kind() != io::ErrorKind::PermissionDenied {
                    b.status = why;
                } else if b.target.is_empty() {
                    b.ask(Entry::Code, &why);
                } else {
                    let entry = Entry::Password(b.target.clone());
                    b.ask(entry, &why);
                }
                typing = true;
            }
            Err(_) => b.status = "Could not connect. Refresh and retry.".into(),
        }
    }
    let connected = link.is_some();
    disconnect.1.display = if connected {
        Display::Flex
    } else {
        Display::None
    };
    disconnect.2.0 = if b.joining.is_some() {
        Color::srgb(0.28, 0.22, 0.22)
    } else if disconnect.0.hovered() {
        Color::srgb(0.68, 0.22, 0.20)
    } else {
        Color::srgb(0.45, 0.16, 0.15)
    };
    hint.0 = if connected {
        "Click / Up/Down Select   R Refresh   C Private game   D Disconnect   Esc Close".into()
    } else {
        "Click / Up/Down Select   R Refresh   C Private game   Esc Close".into()
    };
    if b.entry.is_some() {
        hint.0 = "Enter Join   Esc Cancel".into();
    }
    if connected
        && !typing
        && b.joining.is_none()
        && (keys.just_pressed(KeyD) || disconnect.0.pressed())
    {
        // Disconnect directly to the in-game lobby (#67): release cursor, clear
        // match controls/HUD, and refresh the server list without spawning into
        // the offline range.
        commands.remove_resource::<net::Client>();
        commands.insert_resource(super::frag::Grenades::default());
        flashes.clear_all_remotes();
        flashes.clear_local();
        *c = default();
        p.jog = false;
        super::release_cursor(&mut cursor);
        b.joining = None;
        b.refresh();
        b.status = "Disconnected. Choose a server or press Esc for offline play.".into();
        return;
    }
    // A code needs no list, so it need not wait for the search.
    if !typing && b.joining.is_none() && keys.just_pressed(KeyC) {
        b.ask(Entry::Code, "");
        keyboard.clear();
        typing = true;
    }
    let idle = !typing && b.joining.is_none() && b.lookup.is_none();
    if idle && keys.just_pressed(KeyR) {
        b.refresh()
    }
    let n = b.servers.len();
    if idle && n > 0 {
        for (index, pointer, _) in &mut row_buttons {
            if pointer.just_pressed() && index.0 < n {
                b.selected = index.0;
            }
        }
        if keys.just_pressed(ArrowDown) {
            b.selected = (b.selected + 1) % n;
        }
        if keys.just_pressed(ArrowUp) {
            b.selected = (b.selected + n - 1) % n;
        }
    }
    for (index, pointer, mut background) in &mut row_buttons {
        background.set_if_neq(BackgroundColor(server_background(
            index.0,
            index.0 == b.selected,
            idle && pointer.hovered(),
        )));
    }
    let available = idle
        && b.servers
            .get(b.selected)
            .is_some_and(|s| s.players < s.capacity && s.lan.as_ref().is_none_or(|l| l.joinable));
    join.1.0 = if !available {
        Color::srgb(0.32, 0.36, 0.32)
    } else if join.0.hovered() {
        Color::srgb(1., 0.79, 0.53)
    } else {
        hud_style::MENU_TITLE
    };
    if available && (keys.just_pressed(Enter) || join.0.pressed()) {
        let server = &b.servers[b.selected];
        let addr = server.address.clone();
        let password = server.lan.as_ref().is_some_and(|l| l.password);
        if link.as_ref().is_some_and(|l| l.connected_to(&addr)) {
            b.open = false;
            set_panel(&mut layout_nodes, Display::None);
            return;
        }
        if password {
            b.ask(Entry::Password(addr), "");
        } else {
            b.join(Some(addr), None);
        }
    }
    let mut rows = vec![];
    for (i, s) in b
        .servers
        .iter()
        .enumerate()
        .skip(b.selected / 5 * 5)
        .take(5)
    {
        let tag = if link.as_ref().is_some_and(|l| l.connected_to(&s.address)) {
            "CONNECTED"
        } else if s.lan.as_ref().is_some_and(|l| !l.joinable) {
            "LAN · MISMATCH"
        } else if s.players >= s.capacity {
            "FULL"
        } else {
            match &s.lan {
                Some(Lan { password: true, .. }) => "LAN LOCKED",
                Some(_) => "LAN",
                None => "OPEN",
            }
        };
        let name = match &s.lan {
            Some(l) => format!(
                "{}\n{} on {}",
                s.name,
                l.mode.label(),
                super::match_lobby::map_label(&l.map)
            ),
            None => s.name.clone(),
        };
        rows.push(ServerRow {
            index: i,
            selected: i == b.selected,
            private: s.lan.as_ref().is_some_and(|lan| lan.password),
            cells: [
                String::new(),
                name,
                format!("{}/{}", s.players, s.capacity),
                s.ping_ms.map_or("—".into(), |ms| format!("{ms} ms")),
                tag.into(),
                s.address.clone(),
            ],
        });
    }
    if shown
        .as_ref()
        .is_none_or(|(font, previous)| *font != list_font || *previous != rows)
    {
        commands.entity(*list).despawn_related::<Children>();
        commands.entity(*list).with_children(|table| {
            table_row(table, HEADERS, list_font, None, false);
            for row in &rows {
                table_row(
                    table,
                    row.cells.each_ref().map(String::as_str),
                    list_font,
                    Some((row.index, row.selected)),
                    row.private,
                );
            }
        });
        *shown = Some((list_font, rows));
    }
    for (mut node, _, card_tag, password_tag) in layout_nodes.iter_mut() {
        if card_tag.is_some() {
            node.display = if b.entry.is_some() {
                Display::None
            } else {
                Display::Flex
            };
        } else if password_tag.is_some() {
            node.display = if b.entry.is_some() {
                Display::Flex
            } else {
                Display::None
            };
        }
    }
    if let Some(entry) = &b.entry {
        let prompt = match entry {
            Entry::Code => "Enter the eight-character password shared by the host.".to_owned(),
            Entry::Password(address) => {
                let name = b
                    .servers
                    .iter()
                    .find(|s| &s.address == address)
                    .map_or(address.as_str(), |s| s.name.as_str());
                format!("Enter the password for {name}.")
            }
        };
        let masked = "•".repeat(b.typed.chars().count());
        password_text.0 = format!("{prompt}\n\nPASSWORD: {masked}_");
        if !b.status.is_empty() {
            password_text.0.push_str(&format!("\n\n{}", b.status));
        }
    }
    let mut lines = vec![];
    if !b.status.is_empty() {
        lines.push(b.status.clone())
    }
    if n > 5 {
        let start = b.selected / 5 * 5 + 1;
        lines.push(format!("Servers {start}–{} of {n}", (start + 4).min(n)));
    }
    text.0.0 = lines.join("\n");
    text.2.display = if lines.is_empty() {
        Display::None
    } else {
        Display::Flex
    };
}

#[cfg(test)]
#[test]
#[ignore = "uses the deployed directory and range"]
fn discover_and_join() {
    let servers = discover().unwrap();
    let server = servers.iter().find(|s| s.players < s.capacity).unwrap();
    let mut client = net::Client::with_latency(&server.address, 0).unwrap();
    // Build from the same disk pipeline the live game uses so the test
    // exercises the real startup path instead of the Rust-only baseline.
    let (mut range, mut player) = client.world();
    for _ in 0..96 {
        client
            .update(net::Input::default(), &mut player, &mut range)
            .unwrap();
        std::thread::sleep(std::time::Duration::from_secs_f32(net::DT));
    }
    assert!(client.id > 0 && client.udp());
}

fn listed<'a>(url: &str, servers: &'a [Server]) -> io::Result<&'a str> {
    let target = url.strip_prefix("firstcontact://join/");
    servers
        .iter()
        .find(|s| Some(s.address.as_str()) == target && s.players < s.capacity)
        .map(|s| s.address.as_str())
        .ok_or_else(|| io::Error::other("Server unavailable or full"))
}

pub fn from_url(url: &str) -> io::Result<net::Client> {
    let servers = discover()?;
    let (url, ticket) = url
        .split_once("?ticket=")
        .map_or((url, None), |(url, t)| (url, Some(t)));
    let mut client = net::Client::with_latency(listed(url, &servers)?, 0)?;
    if let Some(t) = ticket {
        if t.len() > 160
            || !t.starts_with("fc1.")
            || !t
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        {
            return Err(io::Error::other("invalid join link"));
        }
        client.identify(t.to_owned())?;
    }
    Ok(client)
}

#[test]
fn web_join_only_accepts_a_listed_open_server() {
    let mut list = [Server {
        name: "Range".into(),
        address: "range.example:4762".into(),
        players: 1,
        capacity: 4,
        ping_ms: None,
        lan: None,
    }];
    let link = "firstcontact://join/range.example:4762";
    assert!(listed(link, &list).is_ok());
    assert!(listed("firstcontact://join/127.0.0.1:4762", &list).is_err());
    assert!(listed(&format!("{link}?launch=true"), &list).is_err());
    list[0].players = 4;
    assert!(listed(link, &list).is_err());
}

#[test]
fn typed_codes_and_passwords_lead_to_a_join() {
    let mut b = Browser::default();
    b.ask(Entry::Code, "");
    b.typed = "abc".into();
    b.submit();
    assert_eq!(
        b.entry,
        Some(Entry::Code),
        "a short code is asked for again"
    );
    assert!(b.joining.is_none() && b.status.contains("8 letters"));
    // Nothing listens here, so the join itself fails.
    let closed = "127.0.0.1:1".to_owned();
    b.ask(Entry::Password(closed.clone()), "Wrong password.");
    assert!(b.typed.is_empty() && b.status == "Wrong password.");
    b.typed = "sesame".into();
    b.submit();
    assert!(b.entry.is_none() && b.typed.is_empty() && b.target == closed);
    assert!(b.joining.take().unwrap().join().unwrap().is_err());
}

#[test]
fn server_ping_measures_a_tcp_listener_without_joining() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    assert!(server_ping(&address).is_some());
    let (socket, _) = listener.accept().unwrap();
    drop(socket);
    drop(listener);
    assert!(server_ping(&address).is_none());
}

#[test]
fn server_table_cells_share_column_widths() {
    let mut app = App::new();
    app.add_systems(Startup, |mut commands: Commands| {
        commands.spawn(List).with_children(|table| {
            table_row(table, HEADERS, 12., None, false);
            table_row(
                table,
                [
                    "",
                    "First Contact Embassy - Deathmatch",
                    "0/4",
                    "24 ms",
                    "OPEN",
                    "example.com:4762",
                ],
                12.,
                Some((0, true)),
                false,
            );
            table_row(
                table,
                ["", "Range", "4/4", "—", "FULL", "127.0.0.1:4762"],
                12.,
                Some((1, false)),
                true,
            );
        });
    });
    app.update();
    let world = app.world_mut();
    let table = world
        .query_filtered::<&Children, With<List>>()
        .single(world)
        .unwrap();
    assert_eq!(table.len(), 3);
    for (row_index, row) in table.iter().enumerate() {
        let cells = world.get::<Children>(row).unwrap();
        assert_eq!(cells.len(), HEADERS.len());
        for (column, (cell, width)) in cells.iter().zip(COLUMN_WIDTHS).enumerate() {
            assert_eq!(world.get::<Node>(cell).unwrap().width, percent(width));
            if column == 0 && row_index > 0 {
                assert_eq!(world.get::<Children>(cell).is_some(), row_index == 2);
                continue;
            }
            assert_eq!(
                world
                    .get::<TextLayout>(world.get::<Children>(cell).unwrap()[0])
                    .unwrap()
                    .linebreak,
                LineBreak::NoWrap
            );
        }
    }
}

#[test]
fn disconnect_returns_to_in_game_lobby_and_dropped_connection_shows_reason() {
    let mut app = App::new();
    app.insert_resource(Browser {
        open: true,
        ..default()
    })
    .insert_resource(super::settings::Settings::default())
    .insert_resource(ButtonInput::<KeyCode>::default())
    .add_message::<KeyboardInput>()
    .insert_resource(Controls::default())
    .insert_resource(Player::default())
    .insert_resource(Range::layout())
    .insert_resource(muzzle_flash::MuzzleFlashes::default())
    .add_systems(
        Startup,
        (setup, |mut commands: Commands| {
            commands.spawn(Window {
                resolution: (758, 360).into(),
                ..default()
            });
        }),
    )
    .add_systems(Update, browse);

    // Two entries exercise mouse selection through the real browsing system.
    app.world_mut().resource_mut::<Browser>().servers = vec![
        Server {
            name: "First server".into(),
            address: "example.com:4762".into(),
            players: 0,
            capacity: 4,
            ping_ms: None,
            lan: Some(Lan {
                mode: net::GameMode::Deathmatch,
                map: "range".into(),
                password: true,
                joinable: true,
            }),
        },
        Server {
            name: "Second server".into(),
            address: "example.com:4763".into(),
            players: 4,
            capacity: 4,
            ping_ms: None,
            lan: None,
        },
    ];
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Enter);
    app.update();
    assert!(matches!(
        app.world().resource::<Browser>().entry,
        Some(Entry::Password(_))
    ));
    assert_eq!(
        app.world_mut()
            .query_filtered::<&Node, With<PasswordPanel>>()
            .single(app.world())
            .unwrap()
            .display,
        Display::Flex
    );
    assert_eq!(
        app.world_mut()
            .query_filtered::<&Node, With<Card>>()
            .single(app.world())
            .unwrap()
            .display,
        Display::None
    );
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::Enter);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .clear_just_pressed(KeyCode::Enter);
    app.world_mut().resource_mut::<Browser>().typed = "test-password".into();
    app.update();
    let prompt = app
        .world_mut()
        .query_filtered::<&Text, With<PasswordText>>()
        .single(app.world())
        .unwrap();
    assert!(!prompt.0.contains("test-password"));
    assert!(prompt.0.contains("••••"));
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    assert!(app.world().resource::<Browser>().entry.is_none());
    assert!(app.world().resource::<Browser>().typed.is_empty());
    assert_eq!(
        app.world_mut()
            .query_filtered::<&Node, With<PasswordPanel>>()
            .single(app.world())
            .unwrap()
            .display,
        Display::None
    );
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::Escape);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .clear_just_pressed(KeyCode::Escape);
    let second = app
        .world_mut()
        .query::<(Entity, &ServerIndex)>()
        .iter(app.world())
        .find_map(|(entity, index)| (index.0 == 1).then_some(entity))
        .unwrap();
    app.world_mut()
        .entity_mut(second)
        .insert(hud_style::Pressed);
    app.update();
    assert_eq!(app.world().resource::<Browser>().selected, 1);
    // A selected full server must still be represented as full.
    assert!(
        app.world_mut()
            .query::<&Text>()
            .iter(app.world())
            .any(|text| text.0 == "FULL")
    );

    // Offline: Disconnect button is hidden and footer omits Disconnect shortcut.
    app.update();
    let disc_display = app
        .world_mut()
        .query_filtered::<&Node, With<Disconnect>>()
        .single(app.world())
        .unwrap()
        .display;
    let footer = app
        .world_mut()
        .query_filtered::<&Text, With<FooterHint>>()
        .single(app.world())
        .unwrap()
        .0
        .clone();
    assert_eq!(disc_display, Display::None);
    assert!(!footer.contains("Disconnect"));

    // Simulate live multiplayer session on Embassy.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let server_thread = std::thread::spawn(move || {
        let _ = net::serve(
            listener,
            super::Level::Embassy,
            &[],
            net::GameMode::Deathmatch,
        );
    });
    let session = net::Client::with_latency(&addr, 0).expect("connect to local embassy server");
    let (embassy_map, embassy_player) = session.world();
    *app.world_mut().resource_mut::<Range>() = embassy_map;
    *app.world_mut().resource_mut::<Player>() = embassy_player;
    app.world_mut().insert_resource(session);
    app.update();

    // Online: Disconnect button is visible and footer shows D Disconnect.
    let disc_display = app
        .world_mut()
        .query_filtered::<&Node, With<Disconnect>>()
        .single(app.world())
        .unwrap()
        .display;
    let footer = app
        .world_mut()
        .query_filtered::<&Text, With<FooterHint>>()
        .single(app.world())
        .unwrap()
        .0
        .clone();
    assert_eq!(disc_display, Display::Flex);
    assert!(footer.contains("D Disconnect"));

    // Press D -> removes net::Client, keeps in-game lobby open, refreshes list, releases cursor (#67).
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyD);
    app.update();
    assert!(app.world().get_resource::<net::Client>().is_none());
    assert!(app.world().resource::<Browser>().open);
    assert!(
        app.world()
            .resource::<Browser>()
            .status
            .contains("Disconnected")
    );
    assert!(
        app.world_mut()
            .query::<&CursorOptions>()
            .single(app.world())
            .unwrap()
            .visible
    );

    // Unexpected connection drop while lobby is closed -> opens lobby and displays reason (#67).
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::KeyD);
    app.world_mut().resource_mut::<Browser>().open = false;
    // A server-directed switch must never send the player through the lobby.
    let mut session = net::Client::with_latency(&addr, 0).expect("rejoin local server");
    let (mut map, mut player) = session.world();
    session.say("/map range".into());
    app.world_mut().insert_resource(session);
    let started = std::time::Instant::now();
    loop {
        app.world_mut()
            .resource_mut::<net::Client>()
            .update(default(), &mut player, &mut map)
            .unwrap();
        app.update();
        assert!(!app.world().resource::<Browser>().open);
        let link = app.world().resource::<net::Client>();
        assert!(link.error.is_none());
        if link.level == super::Level::Range && link.id != 0 {
            break;
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    let mut dropped = app.world_mut().remove_resource::<net::Client>().unwrap();
    dropped.error = Some("server closed connection".into());
    app.world_mut().insert_resource(dropped);
    app.update();
    assert!(app.world().get_resource::<net::Client>().is_none());
    assert!(app.world().resource::<Browser>().open);
    assert!(
        app.world()
            .resource::<Browser>()
            .status
            .contains("server closed connection")
    );
    drop(server_thread);
}
