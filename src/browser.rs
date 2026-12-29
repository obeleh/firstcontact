//! Discovery runs off the render thread. A successful selection hands the live
//! connection to the same prediction code as a direct --connect launch.
use super::{Controls, Player, Range, host::type_text, hud_style, muzzle_flash, net};
use crate::client::hud_style::Button;
use crate::net::hosting;
use bevy::{input::keyboard::KeyboardInput, prelude::*, window::CursorOptions};
use serde::Deserialize;
use std::{
    io,
    thread::{self, JoinHandle},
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
        self.selected = 0;
        self.servers.clear();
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
                        io::Error::other("No game on this network has that code.")
                    })?;
                    if !game.joinable() {
                        return Err(io::Error::other(OTHER_VERSION));
                    }
                    game.address
                }
                (None, None) => return Err(io::Error::other("No server to join.")),
            };
            let mut client = net::Client::join(&address, latency, secret, |p| {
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
            Some(Entry::Code) => match hosting::read_code(&self.typed) {
                Some(code) => self.join(None, Some(code)),
                None => self.ask(Entry::Code, "A join code has 8 letters and digits."),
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

/// Format a server row so the `{players}/{capacity} PLAYERS` count stays on one
/// line, aligned across rows, shortening long server names only when needed.
fn format_server_row(
    selected: bool,
    name: &str,
    players: u8,
    capacity: u8,
    tag: &str,
    address: &str,
    max_cols: usize,
) -> String {
    let count = if tag.is_empty() {
        format!("{players}/{capacity} PLAYERS")
    } else {
        format!("{players}/{capacity} PLAYERS {tag}")
    };
    let prefix = if selected { "> " } else { "  " };
    // Reserve space for prefix + at least 2 spaces + count so count never wraps.
    let name_budget = max_cols
        .saturating_sub(prefix.len() + count.len() + 2)
        .max(10);
    let shown = hud_style::truncate_name(name, name_budget);
    let pad = name_budget.saturating_sub(shown.chars().count()) + 2;
    format!("{prefix}{shown}{:pad$}{count}\n  {address}", "")
}

fn browser_layout(width: f32, height: f32) -> (f32, f32, f32, usize) {
    if width < 860. || height < 460. {
        // Compact layout verified at 758 x 360 so count stays on one line and all controls fit.
        (16., 10., 15., 46)
    } else {
        (24., 14., 18., 58)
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
                    width: px(720),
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
                    Text::new("///  SERVER BROWSER"),
                    TextFont {
                        font_size: FontSize::Px(18.),
                        ..default()
                    },
                    TextColor(hud_style::MENU_TITLE),
                ));
                panel.spawn((
                    List,
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(20.),
                        ..default()
                    },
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
        (&mut Node, Option<&ServerPanel>, Option<&Card>),
        (Or<(With<ServerPanel>, With<Card>)>, Without<Disconnect>),
    >,
    mut text: Single<(&mut Text, &mut TextFont), (With<List>, Without<FooterHint>)>,
    mut hint: Single<&mut Text, (With<FooterHint>, Without<List>)>,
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
        (&mut Node, Option<&ServerPanel>, Option<&Card>),
        (Or<(With<ServerPanel>, With<Card>)>, Without<Disconnect>),
    >,
                     display: Display| {
        for (mut node, panel_tag, _) in nodes.iter_mut() {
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
    if let Some(err) = link.as_ref().and_then(|l| l.error.as_deref()) {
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
    if keys.just_pressed(F2) && !b.open && c.draft.is_none() {
        b.refresh();
        c.active = false;
        c.fire = false;
        c.held = false;
        c.aim.block();
        c.movement = Vec2::ZERO;
        c.peek = 0;
        c.jump = false;
        c.reload = false;
        p.jog = false;
        super::release_cursor(&mut cursor);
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
        if type_text(&mut b.typed, limit, |c| !c.is_control(), &mut keyboard) {
            b.submit();
        } else if keys.just_pressed(Escape) {
            b.entry = None;
            b.status.clear();
        }
    } else {
        keyboard.clear();
    }
    let (pad, gap, list_font, max_cols) = browser_layout(window.width(), window.height());
    for (mut node, _, card_tag) in layout_nodes.iter_mut() {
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
        set_panel(&mut layout_nodes, Display::None);
        return;
    }
    if b.lookup.as_ref().is_some_and(|job| job.is_finished()) {
        match b.lookup.take().unwrap().join() {
            Ok(Ok(servers)) => {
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
        "Up/Down Select   R Refresh   C Join code   D Disconnect   Esc Close".into()
    } else {
        "Up/Down Select   R Refresh   C Join code   Esc Close".into()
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
    let idle = !typing && b.joining.is_none() && b.lookup.is_none();
    // A code needs no list, so it need not wait for the search.
    if !typing && b.joining.is_none() && keys.just_pressed(KeyC) {
        b.ask(Entry::Code, "");
        keyboard.clear();
    }
    if idle && keys.just_pressed(KeyR) {
        b.refresh()
    }
    let n = b.servers.len();
    if idle && n > 0 {
        if keys.just_pressed(ArrowDown) {
            b.selected = (b.selected + 1) % n;
        }
        if keys.just_pressed(ArrowUp) {
            b.selected = (b.selected + n - 1) % n;
        }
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
    let mut lines = vec![];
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
            "LAN OTHER VERSION"
        } else if s.players >= s.capacity {
            "FULL"
        } else {
            match &s.lan {
                Some(Lan { password: true, .. }) => "LAN LOCKED",
                Some(_) => "LAN",
                None => "",
            }
        };
        let place = match &s.lan {
            Some(l) => {
                let map = super::match_lobby::map_label(&l.map);
                format!("{}   {} on {map}", s.address, l.mode.label())
            }
            None => s.address.clone(),
        };
        lines.push(format_server_row(
            i == b.selected,
            &s.name,
            s.players,
            s.capacity,
            tag,
            &place,
            max_cols,
        ));
    }
    if let Some(entry) = &b.entry {
        lines.push(match entry {
            Entry::Code => format!("JOIN CODE: {}_", b.typed.to_uppercase()),
            Entry::Password(_) => format!("PASSWORD: {}_", b.typed),
        });
    }
    if !b.status.is_empty() {
        lines.push(b.status.clone())
    }
    text.0.0 = lines.join("\n\n");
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
fn server_row_keeps_player_count_on_one_line_and_aligned_at_758x360() {
    let (_, _, _, small_cols) = browser_layout(758., 360.);
    let long_row = format_server_row(
        true,
        "First Contact Embassy - Deathmatch",
        0,
        4,
        "",
        "firstcontact.kubemaster.com:30762",
        small_cols,
    );
    let short_row = format_server_row(false, "Range", 4, 4, "FULL", "127.0.0.1:4762", small_cols);
    let long_line1 = long_row.lines().next().unwrap();
    let short_line1 = short_row.lines().next().unwrap();
    assert!(long_line1.contains("0/4 PLAYERS"), "{long_line1}");
    assert!(short_line1.contains("4/4 PLAYERS FULL"), "{short_line1}");
    assert!(long_line1.chars().count() <= small_cols, "{long_line1}");
    assert!(short_line1.chars().count() <= small_cols, "{short_line1}");
    // Count column aligns at the same start offset for consistent non-full rows.
    let short_open = format_server_row(false, "Range", 0, 4, "", "127.0.0.1:4762", small_cols);
    let col_long = long_line1.find("0/4 PLAYERS").unwrap();
    let col_short = short_open
        .lines()
        .next()
        .unwrap()
        .find("0/4 PLAYERS")
        .unwrap();
    assert_eq!(col_long, col_short);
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
    let mut dropped = net::Client::with_latency(&addr, 0).expect("rejoin local server");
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
