//! Discovery runs off the render thread. A successful selection hands the live
//! connection to the same prediction code as a direct --connect launch.
use super::{Controls, Level, Player, Range, muzzle_flash, net};
use bevy::{
    prelude::*,
    window::{CursorGrabMode, CursorOptions},
};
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

#[derive(Resource, Default)]
pub(super) struct Browser {
    pub open: bool,
    latency: u64,
    servers: Vec<Server>,
    selected: usize,
    lookup: Option<JoinHandle<io::Result<Vec<Server>>>>,
    joining: Option<JoinHandle<io::Result<net::Client>>>,
    status: String,
    progress: std::sync::Arc<std::sync::atomic::AtomicUsize>,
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
    fn refresh(&mut self) {
        self.open = true;
        self.selected = 0;
        self.servers.clear();
        self.status = "Looking for servers…".into();
        self.lookup = Some(thread::spawn(discover));
    }
}
#[derive(Component)]
pub(super) struct ServerPanel;
#[derive(Component)]
pub(super) struct List;
#[derive(Component)]
pub(super) struct Join;
#[derive(Component)]
pub(super) struct Disconnect;
#[derive(Component)]
pub(super) struct FooterHint;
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
            BackgroundColor(Color::srgba(0.01, 0.02, 0.018, 0.62)),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: px(650),
                    max_width: percent(95),
                    padding: UiRect::all(px(28)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(18),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.062, 0.085, 0.082)),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new("///  FIRST CONTACT    /    SERVER BROWSER"),
                    TextFont {
                        font_size: 18.,
                        ..default()
                    },
                    TextColor(Color::srgb(1., 0.68, 0.33)),
                ));
                panel.spawn((
                    List,
                    Text::new(""),
                    TextFont {
                        font_size: 20.,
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
                                font_size: 16.,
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
                            Text::new("DISCONNECT TO OFFLINE RANGE    /    D"),
                            TextFont {
                                font_size: 15.,
                                ..default()
                            },
                            TextColor(Color::srgb(0.98, 0.90, 0.88)),
                        ));
                    });
                panel.spawn((
                    FooterHint,
                    Text::new("Up / Down   Select       R   Refresh       Esc   Close"),
                    TextFont {
                        font_size: 15.,
                        ..default()
                    },
                    TextColor(Color::srgb(0.71, 0.76, 0.73)),
                ));
            });
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn browse(
    prefs: Res<super::settings::Settings>,
    mut commands: Commands,
    mut b: ResMut<Browser>,
    keys: Res<ButtonInput<KeyCode>>,
    mut panel: Single<&mut Node, (With<ServerPanel>, Without<Disconnect>)>,
    mut text: Single<&mut Text, (With<List>, Without<FooterHint>)>,
    mut hint: Single<&mut Text, (With<FooterHint>, Without<List>)>,
    mut join: Single<(&Interaction, &mut BackgroundColor), (With<Join>, Without<Disconnect>)>,
    mut disconnect: Single<
        (&Interaction, &mut Node, &mut BackgroundColor),
        (With<Disconnect>, Without<Join>, Without<ServerPanel>),
    >,
    mut c: ResMut<Controls>,
    mut cursor: Single<&mut CursorOptions>,
    mut p: ResMut<Player>,
    mut map: ResMut<Range>,
    mut flashes: ResMut<muzzle_flash::MuzzleFlashes>,
    link: Option<Res<net::Client>>,
) {
    use KeyCode::*;
    if prefs.open || c.feedback {
        return;
    }
    if keys.just_pressed(F2) && !b.open && c.draft.is_none() {
        b.refresh();
        c.active = false;
        c.fire = false;
        c.held = false;
        c.aim = false;
        c.movement = Vec2::ZERO;
        c.peek = 0;
        c.jump = false;
        c.reload = false;
        p.jog = false;
        cursor.visible = true;
        cursor.grab_mode = CursorGrabMode::None;
    }
    panel.display = if b.open { Display::Flex } else { Display::None };
    if !b.open {
        return;
    }
    if b.joining.is_some() {
        let n = b.progress.load(std::sync::atomic::Ordering::Relaxed);
        if n > 0 {
            b.status = format!("Downloading map   {n}%");
        }
    }
    if keys.just_pressed(Escape) && (link.is_some() || !map.0.is_empty()) {
        b.open = false;
        b.joining = None;
        b.lookup = None;
        panel.display = Display::None;
        return;
    }
    if b.lookup.as_ref().is_some_and(|job| job.is_finished()) {
        match b.lookup.take().unwrap().join() {
            Ok(Ok(servers)) => {
                b.servers = servers;
                b.status = if b.servers.is_empty() {
                    "No live servers. Press R to retry.".into()
                } else {
                    String::new()
                };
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
                panel.display = Display::None;
                return;
            }
            // Surface the underlying message — a revision mismatch tells
            // the player to update, which they cannot do if the UI just
            // says "retry".
            Ok(Err(err)) => b.status = err.to_string(),
            Err(_) => b.status = "Could not connect. Refresh and retry.".into(),
        }
    }
    let connected = link.is_some();
    disconnect.1.display = if connected {
        Display::Flex
    } else {
        Display::None
    };
    disconnect.2 .0 = if b.joining.is_some() {
        Color::srgb(0.28, 0.22, 0.22)
    } else if *disconnect.0 == Interaction::Hovered {
        Color::srgb(0.68, 0.22, 0.20)
    } else {
        Color::srgb(0.45, 0.16, 0.15)
    };
    hint.0 = if connected {
        "Up / Down   Select     R   Refresh     D   Disconnect     Esc   Close".into()
    } else {
        "Up / Down   Select       R   Refresh       Esc   Close".into()
    };
    if connected
        && b.joining.is_none()
        && (keys.just_pressed(KeyD) || *disconnect.0 == Interaction::Pressed)
    {
        commands.remove_resource::<net::Client>();
        flashes.clear_all_remotes();
        flashes.clear_local();
        *c = default();
        b.joining = None;
        b.lookup = None;
        match crate::sim::maps::load(Level::Range) {
            Ok(range) => {
                *map = range;
                *p = Level::Range.spawn(0);
                b.open = false;
                b.status.clear();
                panel.display = Display::None;
            }
            Err(_) => {
                *p = Player::default();
                b.status = "Disconnected. Local Range map unavailable.".into();
            }
        }
        return;
    }
    let idle = b.joining.is_none() && b.lookup.is_none();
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
            .is_some_and(|s| s.players < s.capacity);
    join.1.0 = if !available {
        Color::srgb(0.32, 0.36, 0.32)
    } else if *join.0 == Interaction::Hovered {
        Color::srgb(1., 0.79, 0.53)
    } else {
        Color::srgb(1., 0.68, 0.33)
    };
    if available && (keys.just_pressed(Enter) || *join.0 == Interaction::Pressed) {
        let addr = b.servers[b.selected].address.clone();
        if link.as_ref().is_some_and(|l| l.connected_to(&addr)) {
            b.open = false;
            panel.display = Display::None;
            return;
        }
        let latency = b.latency;
        b.status = "Joining...".into();
        b.progress = default();
        let progress = b.progress.clone();
        b.joining = Some(thread::spawn(move || {
            net::Client::join(&addr, latency, |n| {
                progress.store(n, std::sync::atomic::Ordering::Relaxed)
            })
        }));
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
        } else if s.players >= s.capacity {
            "FULL"
        } else {
            ""
        };
        lines.push(format!(
            "{}  {}     {}/{} PLAYERS {}\n     {}",
            if i == b.selected { ">" } else { " " },
            s.name,
            s.players,
            s.capacity,
            tag,
            s.address
        ));
    }
    if !b.status.is_empty() {
        lines.push(b.status.clone())
    }
    text.0 = lines.join("\n\n");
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

pub(crate) fn from_url(url: &str) -> io::Result<net::Client> {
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
    }];
    let link = "firstcontact://join/range.example:4762";
    assert!(listed(link, &list).is_ok());
    assert!(listed("firstcontact://join/127.0.0.1:4762", &list).is_err());
    assert!(listed(&format!("{link}?launch=true"), &list).is_err());
    list[0].players = 4;
    assert!(listed(link, &list).is_err());
}

#[test]
fn disconnect_button_visibility_and_clean_return_to_offline_range() {
    let mut app = App::new();
    app.insert_resource(Browser {
        open: true,
        ..default()
    })
    .insert_resource(super::settings::Settings::default())
    .insert_resource(ButtonInput::<KeyCode>::default())
    .insert_resource(Controls::default())
    .insert_resource(Player::default())
    .insert_resource(Range::layout())
    .insert_resource(muzzle_flash::MuzzleFlashes::default())
    .add_systems(Startup, (setup, |mut commands: Commands| {
        commands.spawn(CursorOptions::default());
    }))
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
        let _ = net::serve(listener, Level::Embassy, &[]);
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
    assert!(footer.contains("D   Disconnect"));

    // Press D -> disconnects cleanly, removes net::Client, closes browser, returns to Range.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyD);
    app.update();
    assert!(app.world().get_resource::<net::Client>().is_none());
    assert!(!app.world().resource::<Browser>().open);
    assert_eq!(app.world().resource::<Range>().3, Level::Range);
    drop(server_thread);
}
