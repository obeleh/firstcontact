//! HOST GAME in the main menu: set up a server, start it on this computer
//! and join it. It runs until the host stops it or closes the game, so the
//! host can leave a match and come back.
use super::server_controls::{column, heading, label, row, setting};
use super::{
    Controls, Player, Range, hud_style, main_menu, match_lobby, pick_list, scene, settings,
};
use crate::client::hud_style::Button;
use crate::net::hosting::{self, Access, Hosted, Hosting, Rules};
use crate::net::radar::{EnemyMap, Sense};
use crate::net::respawns::{self, Respawns};
use crate::net::{self, GameMode, Iff, MAX_PLAYERS};
use crate::weather::{self, Atmosphere, Environment, TIME_STEP, TimeOfDay, Weather};
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use std::{
    io,
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
};

const MODES: [GameMode; 5] = [
    GameMode::Deathmatch,
    GameMode::Team,
    GameMode::Elimination,
    GameMode::Capture,
    GameMode::SearchAndDestroy,
];
const FREEZES: [u8; 5] = [0, 5, 10, 15, 20];
const MINUTES: [u8; 3] = [5, 10, 15];
const KILLS: [u32; 3] = [15, 30, 50];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Privacy {
    #[default]
    Public,
    Password,
    Invite,
}

/// The screen's pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Page {
    #[default]
    Server,
    World,
}

/// A value the host types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Field {
    Name,
    Password,
    Kills,
    Respawns,
    Sun,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Page(Page),
    Lan,
    /// Not built yet; shown so players know it is coming.
    Internet,
    Type(Field),
    Seats(i8),
    Privacy(Privacy),
    NewCode,
    Mode(GameMode),
    Map(usize),
    Iff(Iff),
    Sense(Sense),
    /// Tick or clear every way the minimap learns of enemies.
    Senses(bool),
    Freeze(u8),
    Respawns(Respawns),
    RespawnsBy(i8),
    /// Minutes a deathmatch lasts, 0 for no limit.
    TimeLimit(u8),
    TeamTime(u8),
    TeamKills(u32),
    Bots(i8),
    Skill(u8),
    Time(TimeOfDay),
    Clock(i16),
    /// The sun where the time of day puts it, or one step back or on.
    SunAuto,
    SunTurn(bool),
    Weather(Weather),
    Start,
    Join,
    Stop,
    Back,
}

/// Text that follows the settings.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shown {
    Field(Field),
    Seats,
    Bots,
    Code,
    Clock,
    Sense(Sense),
    /// The map, mode, time and weather picked on the other page.
    World,
    Status,
}

/// Parts that show only with some settings.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Setup,
    Page(Page),
    Running,
    Password,
    Code,
    Deathmatch,
    Team,
    Rounds,
}

#[derive(Component)]
pub(super) struct Root;
#[derive(Component)]
pub(super) struct HostBtn(Act);

type Joining = JoinHandle<io::Result<net::Client>>;

#[derive(Resource)]
pub(super) struct HostMenu {
    pub open: bool,
    pub page: Page,
    name: String,
    map: String,
    mode: GameMode,
    seats: u8,
    privacy: Privacy,
    password: String,
    code: String,
    rules: Rules,
    maps: Vec<String>,
    typing: Option<Field>,
    /// The number being typed.
    number: String,
    running: Option<Hosted>,
    joining: Option<Joining>,
    progress: Arc<Mutex<Option<net::Progress>>>,
    status: String,
}

impl Default for HostMenu {
    fn default() -> Self {
        let name = net::saved_nickname().map_or("My game".into(), |n| format!("{n}'s game"));
        Self {
            open: false,
            page: Page::Server,
            name: name.chars().take(hosting::NAME_LIMIT).collect(),
            map: "range".into(),
            mode: GameMode::Deathmatch,
            seats: 8,
            privacy: Privacy::Public,
            password: String::new(),
            code: String::new(),
            rules: Rules::default(),
            maps: crate::sim::maps::discover_maps(),
            typing: None,
            number: String::new(),
            running: None,
            joining: None,
            progress: default(),
            status: String::new(),
        }
    }
}

impl HostMenu {
    pub fn show(&mut self) {
        self.open = true;
        self.typing = None;
        if self.running.is_none() {
            self.status.clear();
        }
    }

    fn hosting(&self) -> Hosting {
        Hosting {
            name: self.name.trim().into(),
            port: 0,
            map: self.map.clone(),
            mode: self.mode,
            max_players: self.seats,
            access: match self.privacy {
                Privacy::Public => Access::Public,
                Privacy::Password => Access::Password(self.password.clone()),
                Privacy::Invite => Access::Invite(self.code.clone()),
            },
            rules: self.rules.clone(),
        }
    }

    /// Takes a number being typed into the rules, unless it is out of range.
    fn stop_typing(&mut self) {
        let Ok(typed) = self.number.parse::<u16>() else {
            self.typing = None;
            return;
        };
        match (self.typing.take(), typed) {
            (Some(Field::Kills), 1..) if u32::from(typed) <= net::TEAM_KILLS_MAX => {
                self.rules.team_kills = typed.into();
            }
            (Some(Field::Respawns), 1..) if typed <= respawns::MAX.into() => {
                self.rules.respawns = self.respawns().with_count(typed as u8);
            }
            (Some(Field::Sun), 1..=360) => self.rules.sun = Some(typed),
            _ => {}
        }
    }

    /// The respawn rule as the picked mode plays it.
    fn respawns(&self) -> Respawns {
        self.rules.respawns.in_mode(self.mode)
    }

    /// Where the sun stands: turned by the host, or where the time of day
    /// puts it. `None` while the map decides.
    fn sun(&self) -> Option<u16> {
        let time = self.rules.environment.time;
        let auto = || {
            let env = Environment { time, ..default() };
            weather::bearing(Atmosphere::new(None, env).sun_direction)
        };
        self.rules
            .sun
            .or_else(|| (time != TimeOfDay::Default).then(auto))
    }

    /// Whether `act` has no use with the settings picked, so it is greyed out.
    fn off(&self, act: Act) -> bool {
        match act {
            Act::Respawns(rule) => !rule.fits(self.mode),
            Act::RespawnsBy(_) | Act::Type(Field::Respawns) => self.respawns().count().is_none(),
            _ => false,
        }
    }

    fn fresh_code(&mut self) {
        match hosting::new_code() {
            Ok(code) => self.code = code,
            Err(e) => self.status = format!("Could not make an invite password: {e}"),
        }
    }

    /// Changes a setting. Starting, joining and leaving happen in [`update`].
    fn set(&mut self, act: Act) {
        if self.off(act) {
            return;
        }
        let (respawns, sun) = (self.respawns(), self.sun());
        let rules = &mut self.rules;
        match act {
            Act::Seats(by) => {
                self.seats = self
                    .seats
                    .saturating_add_signed(by)
                    .clamp(2, MAX_PLAYERS as u8);
                rules.bots = rules.bots.min(self.seats - 1);
            }
            Act::Bots(by) => {
                rules.bots = rules.bots.saturating_add_signed(by).min(self.seats - 1);
            }
            Act::Privacy(privacy) => {
                self.privacy = privacy;
                if privacy == Privacy::Invite && self.code.is_empty() {
                    self.fresh_code();
                }
                if privacy == Privacy::Password && self.password.is_empty() {
                    self.typing = Some(Field::Password);
                }
            }
            Act::NewCode => self.fresh_code(),
            Act::Mode(mode) => self.mode = mode,
            Act::Map(i) => {
                if let Some(map) = self.maps.get(i) {
                    self.map.clone_from(map);
                }
            }
            Act::Iff(mode) => rules.iff = mode,
            Act::Page(page) => self.page = page,
            Act::Sense(sense) => rules.enemy_map = rules.enemy_map.toggled(sense),
            Act::Senses(on) => rules.enemy_map = if on { EnemyMap::ON } else { EnemyMap::OFF },
            Act::Freeze(seconds) => rules.freeze = seconds,
            // The one in force keeps its number.
            Act::Respawns(rule) if rule.same_kind(respawns) => {}
            Act::Respawns(rule) => rules.respawns = rule,
            Act::RespawnsBy(by) => {
                let n = respawns.count().unwrap_or(respawns::DEFAULT);
                rules.respawns = respawns.with_count(n.saturating_add_signed(by));
            }
            Act::SunAuto => rules.sun = None,
            Act::SunTurn(on) => {
                let from = sun.unwrap_or(weather::bearing(weather::SUN_DIRECTION));
                rules.sun = Some(weather::turned(from, on));
            }
            Act::TimeLimit(0) => rules.time_limit = None,
            Act::TimeLimit(minutes) => rules.time_limit = Some(minutes.into()),
            Act::TeamTime(minutes) => rules.team_minutes = minutes.into(),
            Act::TeamKills(kills) => rules.team_kills = kills,
            Act::Skill(skill) => rules.bot_skill = skill,
            Act::Time(time) => rules.environment.time = time,
            Act::Clock(by) => rules.environment.time = rules.environment.time.stepped(by),
            Act::Weather(weather) => rules.environment.weather = weather,
            Act::Type(field) => {
                self.number = match field {
                    Field::Kills => rules.team_kills.to_string(),
                    _ => String::new(),
                };
                self.typing = Some(field);
            }
            Act::Internet => {
                self.status = "Internet hosting is a work in progress. LAN works now.".into();
            }
            Act::Lan | Act::Start | Act::Join | Act::Stop | Act::Back => {}
        }
    }

    /// Whether `act` is the setting in force.
    fn lit(&self, act: Act) -> bool {
        let rules = &self.rules;
        match act {
            Act::Lan => true,
            Act::Type(field) => self.typing == Some(field),
            Act::Privacy(privacy) => self.privacy == privacy,
            Act::Mode(mode) => self.mode == mode,
            Act::Map(i) => self.maps.get(i) == Some(&self.map),
            Act::Iff(mode) => rules.iff == mode,
            Act::Page(page) => self.page == page,
            Act::Sense(sense) => rules.enemy_map.has(sense),
            Act::Freeze(seconds) => rules.freeze == seconds,
            Act::Respawns(rule) => rule.same_kind(self.respawns()),
            Act::SunAuto => rules.sun.is_none(),
            Act::TimeLimit(minutes) => rules.time_limit.unwrap_or(0) == u32::from(minutes),
            Act::TeamTime(minutes) => rules.team_minutes == u32::from(minutes),
            Act::TeamKills(kills) => rules.team_kills == kills,
            Act::Skill(skill) => rules.bot_skill == skill,
            Act::Time(time) => rules.environment.time == time,
            Act::Weather(weather) => rules.environment.weather == weather,
            _ => false,
        }
    }

    fn part(&self, part: Part) -> bool {
        match part {
            Part::Setup => self.running.is_none(),
            Part::Page(page) => self.running.is_none() && self.page == page,
            Part::Running => self.running.is_some(),
            Part::Password => self.privacy == Privacy::Password,
            Part::Code => self.privacy == Privacy::Invite,
            Part::Deathmatch => self.mode == GameMode::Deathmatch,
            Part::Team => self.mode == GameMode::Team,
            Part::Rounds => !matches!(self.mode, GameMode::Deathmatch),
        }
    }

    fn text(&self, shown: Shown) -> String {
        let caret = |field| {
            if self.typing == Some(field) { "_" } else { "" }
        };
        match shown {
            Shown::Field(Field::Name) => format!("{}{}", self.name, caret(Field::Name)),
            Shown::Field(Field::Password) if self.password.is_empty() && self.typing.is_none() => {
                "Click to type".into()
            }
            Shown::Field(Field::Password) => {
                format!("{}{}", self.password, caret(Field::Password))
            }
            Shown::Field(field @ (Field::Kills | Field::Respawns | Field::Sun))
                if self.typing == Some(field) =>
            {
                format!("{}_", self.number)
            }
            Shown::Field(Field::Respawns) => match self.respawns() {
                Respawns::Unlimited => "--".into(),
                rule => rule.count().unwrap_or(0).to_string(),
            },
            Shown::Field(Field::Sun) => self.sun().map_or("--".into(), |d| d.to_string()),
            Shown::Field(Field::Kills) if KILLS.contains(&self.rules.team_kills) => "Custom".into(),
            Shown::Field(Field::Kills) => self.rules.team_kills.to_string(),
            Shown::Seats => self.seats.to_string(),
            Shown::Bots => self.rules.bots.to_string(),
            Shown::Code => hosting::show_code(&self.code),
            Shown::Clock => match self.rules.environment.time.minutes() {
                Some(_) if !matches!(self.rules.environment.time, TimeOfDay::At(_)) => {
                    let minutes = self.rules.environment.time.minutes().unwrap_or(0);
                    TimeOfDay::At(minutes).name()
                }
                Some(_) => self.rules.environment.time.name(),
                None => "--:--".into(),
            },
            Shown::Sense(sense) => {
                let on = self.rules.enemy_map.has(sense);
                format!("[{}] {}", if on { "x" } else { " " }, sense.label())
            }
            Shown::World => {
                let sky = self.rules.environment;
                let sun = self.rules.sun;
                format!(
                    "{}, {}\nTime: {}, weather: {}{}",
                    match_lobby::map_label(&self.map),
                    self.mode.label(),
                    sky.time.name(),
                    sky.weather.label(),
                    sun.map_or(String::new(), |d| format!(", sun: {d} degrees"))
                )
            }
            Shown::Status => self.status.clone(),
        }
    }

    /// What the host tells friends while the server runs.
    fn invitation(hosted: &Hosted) -> String {
        let h = &hosted.hosting;
        let place = hosting::local_address().map_or_else(
            || format!("port {}", h.port),
            |ip| format!("{ip}:{}", h.port),
        );
        let entry = match &h.access {
            Access::Public => "Public: friends see it under JOIN GAME.".into(),
            Access::Password(word) => {
                format!("Friends see it under JOIN GAME. The password is {word}")
            }
            Access::Invite(code) => format!(
                "Invite only: friends press C under JOIN GAME and enter the password {}",
                hosting::show_code(code)
            ),
        };
        format!("{} is running on your network at {place}.\n{entry}", h.name)
    }

    fn join(&mut self) {
        let Some(hosted) = &self.running else {
            return;
        };
        let (address, secret) = (hosted.address(), hosted.secret());
        self.progress = default();
        let progress = self.progress.clone();
        self.status = "Starting...".into();
        self.joining = Some(thread::spawn(move || {
            let mut client = hosting::join_own(&address, secret, |p| {
                *progress.lock().unwrap_or_else(|e| e.into_inner()) = Some(p);
            })?;
            if let Some(name) = net::saved_nickname() {
                let _ = client.identify(format!("name:{name}"));
            }
            Ok(client)
        }));
    }

    fn start(&mut self) {
        let hosting = self.hosting();
        if let Err(why) = hosting.check() {
            self.status = why;
            return;
        }
        match Hosted::start(hosting) {
            Ok(hosted) => {
                self.running = Some(hosted);
                self.join();
            }
            Err(e) => self.status = format!("Could not start the server: {e}"),
        }
    }

    /// Follows the server and the host's own join. Returns the session once.
    fn follow(&mut self) -> Option<net::Client> {
        if let Some(why) = self.running.as_mut().and_then(Hosted::stopped) {
            self.running = None;
            self.joining = None;
            self.status = why;
            return None;
        }
        if !self.joining.as_ref()?.is_finished() {
            let progress = *self.progress.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(progress) = progress {
                self.status = format!("Joining: {}", progress.label());
            }
            return None;
        }
        let result = self.joining.take()?.join();
        let hosted = self.running.as_ref()?;
        match result {
            Ok(Ok(client)) => {
                self.status = Self::invitation(hosted);
                Some(client)
            }
            Ok(Err(e)) => {
                self.status = format!("Could not join your server: {e}");
                None
            }
            Err(_) => {
                self.status = "Could not join your server.".into();
                None
            }
        }
    }
}

fn button(act: Act, text: &str) -> impl Bundle {
    (
        Button,
        HostBtn(act),
        Node {
            padding: UiRect::axes(px(7), px(4)),
            border: UiRect::all(px(1.)),
            flex_shrink: 0.,
            ..default()
        },
        BackgroundColor(hud_style::MENU_BUTTON),
        BorderColor::all(hud_style::BORDER_NORMAL),
        children![label(text, 12., hud_style::MENU_TEXT)],
    )
}

fn large(act: Act, text: &str, accent: Color) -> impl Bundle {
    (
        Button,
        HostBtn(act),
        Node {
            padding: UiRect::axes(px(16), px(9)),
            border: UiRect::all(px(1.5)),
            ..default()
        },
        BackgroundColor(hud_style::MENU_BUTTON),
        BorderColor::all(accent),
        children![label(text, 14., hud_style::MENU_TEXT)],
    )
}

/// A value the host clicks to type.
fn typed(field: Field, width: f32) -> impl Bundle {
    (
        Button,
        HostBtn(Act::Type(field)),
        Node {
            min_width: px(width),
            padding: UiRect::axes(px(7), px(4)),
            border: UiRect::all(px(1.)),
            ..default()
        },
        BackgroundColor(hud_style::MENU_BUTTON),
        BorderColor::all(hud_style::BORDER_NORMAL),
        children![(Shown::Field(field), label("", 12., hud_style::MENU_TEXT))],
    )
}

/// An option with a box to tick.
fn ticked(sense: Sense) -> impl Bundle {
    (
        Button,
        HostBtn(Act::Sense(sense)),
        Node {
            padding: UiRect::axes(px(7), px(4)),
            border: UiRect::all(px(1.)),
            flex_shrink: 0.,
            ..default()
        },
        BackgroundColor(hud_style::MENU_BUTTON),
        BorderColor::all(hud_style::BORDER_NORMAL),
        children![(Shown::Sense(sense), label("", 12., hud_style::MENU_TEXT))],
    )
}

/// A number between its `<<` and `>>`.
fn stepper(row: &mut ChildSpawnerCommands, less: Act, shown: Shown, more: Act) {
    row.spawn(button(less, "<<"));
    row.spawn((
        shown,
        label("", 13., hud_style::MENU_TEXT),
        Node {
            min_width: px(44),
            ..default()
        },
        TextLayout::justify(Justify::Center),
    ));
    row.spawn(button(more, ">>"));
}

fn part(part: Part) -> impl Bundle {
    (
        part,
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(7),
            ..default()
        },
    )
}

pub(super) fn setup(mut commands: Commands, menu: Res<HostMenu>) {
    let amber = hud_style::MENU_TITLE;
    let warn = Color::srgb(0.95, 0.45, 0.35);
    let go = Color::srgb(0.55, 0.85, 0.55);
    let muted = scene::color(hud_style::TEXT_SECONDARY);
    commands
        .spawn((
            Root,
            GlobalZIndex(27),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            },
            BackgroundColor(settings::pal::BACKDROP),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: px(960),
                    max_width: percent(98),
                    padding: UiRect::all(px(18)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(10),
                    ..default()
                },
                BackgroundColor(hud_style::MENU_PANEL),
                hud_style::panel_outline(hud_style::BORDER_NORMAL),
            ))
            .with_children(|card| {
                card.spawn(label("///  HOST GAME", 18., amber));
                card.spawn((Part::Setup, row())).with_children(|tabs| {
                    tabs.spawn(large(Act::Page(Page::Server), "Server & Match", amber));
                    let world = Act::Page(Page::World);
                    tabs.spawn(large(world, "Map, Mode & Environment", amber));
                });
                card.spawn((Part::Page(Page::World), columns(16.)))
                    .with_children(|columns| world_settings(columns, &menu.maps, muted, amber));
                card.spawn((Part::Page(Page::Server), columns(28.)))
                    .with_children(|columns| {
                        columns.spawn(column()).with_children(|left| {
                            server_settings(left, muted, amber);
                        });
                        columns.spawn(column()).with_children(|right| {
                            match_settings(right, muted, amber);
                        });
                    });
                card.spawn((
                    Shown::Status,
                    label("", 13., amber),
                    Node {
                        min_height: px(17),
                        ..default()
                    },
                ));
                card.spawn(row()).with_children(|line| {
                    line.spawn((Part::Setup, row())).with_children(|line| {
                        line.spawn(large(Act::Start, "START SERVER", go));
                    });
                    line.spawn((Part::Running, row())).with_children(|line| {
                        line.spawn(large(Act::Join, "JOIN YOUR SERVER", go));
                        line.spawn(large(Act::Stop, "STOP SERVER", warn));
                    });
                    line.spawn(large(Act::Back, "BACK   /   ESC", hud_style::BORDER_NORMAL));
                });
            });
        });
}

fn columns(gap: f32) -> Node {
    Node {
        column_gap: px(gap),
        align_items: AlignItems::FlexStart,
        ..default()
    }
}

/// Map, mode, time and weather, each in its own list.
fn world_settings(columns: &mut ChildSpawnerCommands, maps: &[String], muted: Color, amber: Color) {
    let mut side = |name: &str, rows: Vec<(Act, String)>, clock: bool| {
        columns.spawn(column()).with_children(|side| {
            side.spawn(heading(name, amber));
            pick_list::list(side, (), |list| {
                for (act, name) in rows {
                    list.spawn((HostBtn(act), pick_list::item(&name)));
                }
            });
            if clock {
                side.spawn(row()).with_children(|row| {
                    row.spawn(label("CLOCK", 11., muted));
                    let (less, more) = (Act::Clock(-TIME_STEP), Act::Clock(TIME_STEP));
                    stepper(row, less, Shown::Clock, more);
                });
                side.spawn(label("SUN DIRECTION (DEGREES)", 11., muted));
                side.spawn(row()).with_children(|row| {
                    row.spawn(button(Act::SunAuto, "Auto"));
                    row.spawn(button(Act::SunTurn(false), "<<"));
                    row.spawn(typed(Field::Sun, 44.));
                    row.spawn(button(Act::SunTurn(true), ">>"));
                });
            }
        });
    };
    let modes = MODES.map(|m| (Act::Mode(m), m.label().to_owned()));
    side("MODE", modes.into(), false);
    let maps = maps.iter().enumerate();
    let maps = maps.map(|(i, slug)| (Act::Map(i), match_lobby::map_label(slug).to_string()));
    side("MAP", maps.collect(), false);
    let times = TimeOfDay::ALL.map(|t| (Act::Time(t), t.label().to_owned()));
    side("TIME OF DAY", times.into(), true);
    let skies = Weather::ALL.map(|w| (Act::Weather(w), w.label().to_owned()));
    side("WEATHER", skies.into(), false);
}

fn server_settings(left: &mut ChildSpawnerCommands, muted: Color, amber: Color) {
    left.spawn(heading("HOSTING", amber));
    left.spawn(row()).with_children(|row| {
        row.spawn(button(Act::Lan, "LAN"));
        row.spawn(button(Act::Internet, "Internet (Offline, WIP)"));
    });
    left.spawn(label(
        "Players on your local network can join. If Windows asks, allow First Contact on \
         private networks.",
        11.,
        muted,
    ));
    left.spawn(heading("SERVER", amber));
    setting(left, "SERVER NAME", muted, |row| {
        row.spawn(typed(Field::Name, 270.));
    });
    setting(left, "MAX PLAYERS", muted, |row| {
        stepper(row, Act::Seats(-1), Shown::Seats, Act::Seats(1));
        row.spawn(label("bots included", 11., muted));
    });
    setting(left, "PRIVACY", muted, |row| {
        row.spawn(button(Act::Privacy(Privacy::Public), "Public"));
        row.spawn(button(Act::Privacy(Privacy::Password), "Password"));
        row.spawn(button(Act::Privacy(Privacy::Invite), "Invite only"));
    });
    left.spawn(part(Part::Password)).with_children(|part| {
        setting(part, "PASSWORD", muted, |row| {
            row.spawn(typed(Field::Password, 270.));
        });
    });
    left.spawn(part(Part::Code)).with_children(|part| {
        setting(part, "INVITE PASSWORD", muted, |row| {
            row.spawn((Shown::Code, label("", 15., amber)));
            row.spawn(button(Act::NewCode, "New password"));
        });
    });
    left.spawn(heading("MAP, MODE & ENVIRONMENT", amber));
    left.spawn((Shown::World, label("", 12., hud_style::MENU_TEXT)));
}

fn match_settings(right: &mut ChildSpawnerCommands, muted: Color, amber: Color) {
    right.spawn(heading("MATCH SETTINGS", amber));
    setting(right, "IFF", muted, |row| {
        for mode in Iff::ALL {
            row.spawn(button(Act::Iff(mode), mode.label()));
        }
    });
    setting(right, "ENEMY MINIMAP APPEARANCE", muted, |row| {
        for sense in Sense::ALL {
            row.spawn(ticked(sense));
        }
    });
    setting(right, "", muted, |row| {
        row.spawn(button(Act::Senses(true), "All ON"));
        row.spawn(button(Act::Senses(false), "All OFF"));
    });
    right.spawn(part(Part::Rounds)).with_children(|part| {
        setting(part, "FREEZE TIME", muted, |row| {
            for seconds in FREEZES {
                let name = match seconds {
                    0 => "Off".into(),
                    s => format!("{s}s"),
                };
                row.spawn(button(Act::Freeze(seconds), &name));
            }
        });
    });
    setting(right, "RESPAWNS", muted, |row| {
        for rule in Respawns::ALL {
            row.spawn(button(Act::Respawns(rule), rule.label()));
        }
    });
    setting(right, "", muted, |row| {
        row.spawn(button(Act::RespawnsBy(-1), "<<"));
        row.spawn(typed(Field::Respawns, 34.));
        row.spawn(button(Act::RespawnsBy(1), ">>"));
    });
    right.spawn(part(Part::Deathmatch)).with_children(|part| {
        setting(part, "TIME LIMIT", muted, |row| {
            for minutes in MINUTES {
                row.spawn(button(Act::TimeLimit(minutes), &format!("{minutes} min")));
            }
            row.spawn(button(Act::TimeLimit(0), "No limit"));
        });
    });
    right.spawn(part(Part::Team)).with_children(|part| {
        setting(part, "TIME LIMIT", muted, |row| {
            for minutes in MINUTES {
                row.spawn(button(Act::TeamTime(minutes), &format!("{minutes} min")));
            }
        });
        setting(part, "WINNING SCORE", muted, |row| {
            for kills in KILLS {
                row.spawn(button(Act::TeamKills(kills), &kills.to_string()));
            }
            row.spawn(typed(Field::Kills, 60.));
        });
    });
    setting(right, "BOTS", muted, |row| {
        stepper(row, Act::Bots(-1), Shown::Bots, Act::Bots(1));
    });
    setting(right, "BOT SKILL", muted, |row| {
        for skill in 1..=5 {
            row.spawn(button(Act::Skill(skill), &skill.to_string()));
        }
    });
}

/// Adds typed characters to `text`. Returns true when Enter ends it.
pub(super) fn type_text(
    text: &mut String,
    limit: usize,
    takes: impl Fn(char) -> bool,
    keyboard: &mut MessageReader<KeyboardInput>,
) -> bool {
    let mut enter = false;
    for event in keyboard.read().filter(|e| e.state.is_pressed()) {
        match (&event.logical_key, &event.text) {
            (Key::Enter, _) => enter = true,
            (Key::Backspace, _) => {
                text.pop();
            }
            (_, Some(typed)) => {
                let room = limit.saturating_sub(text.chars().count());
                text.extend(typed.chars().filter(|&c| takes(c)).take(room));
            }
            _ => {}
        }
    }
    enter
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update(
    mut commands: Commands,
    mut menu: ResMut<HostMenu>,
    link: Option<Res<net::Client>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut keyboard: MessageReader<KeyboardInput>,
    pressed: Query<&HostBtn, Added<hud_style::Pressed>>,
    mut root: Single<&mut Node, (With<Root>, Without<Part>)>,
    mut parts: Query<(&Part, &mut Node), Without<Root>>,
    mut texts: Query<(&Shown, &mut Text)>,
    mut buttons: Query<(
        &HostBtn,
        &hud_style::Hovered,
        &mut BackgroundColor,
        &Children,
    )>,
    mut labels: Query<&mut TextColor>,
    mut world: (ResMut<Range>, ResMut<Player>, ResMut<Controls>),
) {
    let display = |on| if on { Display::Flex } else { Display::None };
    if link.is_some() {
        menu.open = false;
    }
    if !menu.open {
        root.display = Display::None;
        keyboard.clear();
        return;
    }
    let menu = &mut *menu;
    if let Some(session) = menu.follow() {
        (*world.0, *world.1) = session.world();
        *world.2 = default();
        commands.insert_resource(session);
        menu.open = false;
        root.display = Display::None;
        return;
    }
    // Read before the clicks, so the key that ends a value stays out of the next.
    match menu.typing {
        Some(field) => {
            let (text, limit) = match field {
                Field::Name => (&mut menu.name, hosting::NAME_LIMIT),
                Field::Password => (&mut menu.password, hosting::PASSWORD_LIMIT),
                Field::Kills | Field::Sun => (&mut menu.number, 3),
                Field::Respawns => (&mut menu.number, 2),
            };
            let takes = |c: char| match field {
                Field::Kills | Field::Respawns | Field::Sun => c.is_ascii_digit(),
                Field::Name | Field::Password => !c.is_control(),
            };
            if type_text(text, limit, takes, &mut keyboard) || keys.just_pressed(KeyCode::Escape) {
                menu.stop_typing();
            }
        }
        None => {
            keyboard.clear();
            if keys.just_pressed(KeyCode::Escape) {
                menu.open = false;
            }
        }
    }
    for HostBtn(act) in &pressed {
        menu.stop_typing();
        match act {
            Act::Back => menu.open = false,
            Act::Start if menu.running.is_none() => menu.start(),
            Act::Join if menu.joining.is_none() => menu.join(),
            Act::Stop => {
                menu.running = None;
                menu.joining = None;
                menu.status = "Server stopped.".into();
            }
            // The settings are fixed once the server runs; F5 changes them.
            act if menu.running.is_none() => menu.set(*act),
            _ => {}
        }
    }
    root.display = display(menu.open);
    for (part, mut node) in &mut parts {
        let display = display(menu.part(*part));
        if node.display != display {
            node.display = display;
        }
    }
    for (shown, mut text) in &mut texts {
        let new = menu.text(*shown);
        if text.0 != new {
            text.0 = new;
        }
    }
    for (HostBtn(act), hovered, mut color, children) in &mut buttons {
        if matches!(act, Act::Respawns(_) | Act::RespawnsBy(_))
            || *act == Act::Type(Field::Respawns)
        {
            let shade = if menu.off(*act) {
                scene::color(hud_style::TEXT_MUTED).with_alpha(0.55)
            } else {
                hud_style::MENU_TEXT
            };
            for child in children {
                if let Ok(mut text) = labels.get_mut(*child) {
                    text.set_if_neq(TextColor(shade));
                }
            }
        }
        let new = if *act == Act::Internet || menu.off(*act) {
            Color::srgba(0.04, 0.05, 0.05, 0.55)
        } else if menu.lit(*act) {
            Color::srgba(0.55, 0.42, 0.12, 0.96)
        } else {
            main_menu::shade(false, hovered.get())
        };
        color.set_if_neq(BackgroundColor(new));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu() -> HostMenu {
        HostMenu {
            open: true,
            name: "Test".into(),
            ..default()
        }
    }

    #[test]
    fn the_choices_become_the_server_settings() {
        let mut m = menu();
        let map = m.maps.iter().position(|slug| slug == "embassy").unwrap();
        for act in [
            Act::Mode(GameMode::Team),
            Act::Map(map),
            Act::Privacy(Privacy::Invite),
            Act::Seats(-1),
            Act::Iff(Iff::Off),
            Act::Senses(false),
            Act::Sense(Sense::Sight),
            Act::Freeze(5),
            Act::TimeLimit(15),
            Act::TeamTime(5),
            Act::TeamKills(50),
            Act::Bots(1),
            Act::Skill(5),
            Act::Time(TimeOfDay::Dawn),
            Act::Clock(TIME_STEP),
            Act::Weather(Weather::Snow),
        ] {
            m.set(act);
        }
        let h = m.hosting();
        assert_eq!(h.check(), Ok(()));
        assert_eq!(
            (h.map.as_str(), h.mode, h.max_players),
            ("embassy", GameMode::Team, 7)
        );
        assert!(matches!(&h.access, Access::Invite(code) if *code == m.code));
        let rules = &h.rules;
        assert_eq!(
            (rules.iff, rules.enemy_map),
            (Iff::Off, EnemyMap::parse("los").unwrap())
        );
        assert_eq!((rules.freeze, rules.time_limit), (5, Some(15)));
        assert_eq!((rules.team_minutes, rules.team_kills), (5, 50));
        assert_eq!((rules.bots, rules.bot_skill), (1, 5));
        assert_eq!(rules.environment.time, TimeOfDay::At(7 * 60));
        assert_eq!(rules.environment.weather, Weather::Snow);
        m.set(Act::TimeLimit(0));
        assert_eq!(m.hosting().rules.time_limit, None);
        // Fewer seats take bots out, never the host's own seat.
        for _ in 0..30 {
            m.set(Act::Bots(1));
        }
        assert_eq!(m.rules.bots, 6);
        for _ in 0..30 {
            m.set(Act::Seats(-1));
        }
        assert_eq!((m.seats, m.rules.bots), (2, 1));
    }

    #[test]
    fn respawns_and_the_sun_reach_the_server_settings() {
        let shown = |m: &HostMenu, field| m.text(Shown::Field(field));
        let mut m = menu();
        // Deathmatch: no limit to change yet, and no teams to share one.
        assert_eq!(shown(&m, Field::Respawns), "--");
        assert!(m.off(Act::RespawnsBy(1)) && m.off(Act::Respawns(Respawns::Team(4))));
        m.set(Act::Respawns(Respawns::Team(4)));
        assert_eq!(m.rules.respawns, Respawns::Unlimited);
        m.set(Act::Respawns(Respawns::None));
        assert_eq!(shown(&m, Field::Respawns), "0");
        m.set(Act::RespawnsBy(1));
        assert_eq!(m.rules.respawns, Respawns::None);
        m.set(Act::Mode(GameMode::Team));
        m.set(Act::Respawns(Respawns::Team(respawns::DEFAULT)));
        assert_eq!(shown(&m, Field::Respawns), "4");
        m.set(Act::RespawnsBy(1));
        m.set(Act::Respawns(Respawns::Team(respawns::DEFAULT)));
        assert_eq!(shown(&m, Field::Respawns), "5", "it keeps its number");
        for (typed, want) in [("12", 12), ("0", 12), ("", 12)] {
            m.set(Act::Type(Field::Respawns));
            m.number = typed.into();
            m.stop_typing();
            assert_eq!(m.rules.respawns, Respawns::Team(want), "{typed:?}");
        }

        assert_eq!(shown(&m, Field::Sun), "--", "the map's own light");
        m.set(Act::Time(TimeOfDay::Dawn));
        let dawn: u16 = shown(&m, Field::Sun).parse().unwrap();
        m.set(Act::SunTurn(true));
        assert_eq!(m.rules.sun, Some(weather::turned(dawn, true)));
        for (typed, want) in [("90", 90), ("361", 90), ("0", 90)] {
            m.set(Act::Type(Field::Sun));
            m.number = typed.into();
            m.stop_typing();
            assert_eq!(m.rules.sun, Some(want), "{typed:?}");
        }
        assert!(m.text(Shown::World).contains("sun: 90 degrees"));

        // The server gets them as JSON, where nothing may be lost.
        let sent = serde_json::to_string(&m.hosting()).unwrap();
        let hosting: Hosting = serde_json::from_str(&sent).unwrap();
        assert_eq!(hosting.check(), Ok(()));
        assert_eq!(hosting.rules.respawns, Respawns::Team(12));
        assert_eq!(hosting.rules.sun, Some(90));
        m.set(Act::SunAuto);
        assert_eq!(m.rules.sun, None);
    }

    #[test]
    fn a_password_and_a_score_are_typed() {
        let mut m = menu();
        m.set(Act::Privacy(Privacy::Password));
        assert_eq!(m.typing, Some(Field::Password), "it asks for one at once");
        m.start();
        assert!(
            m.running.is_none() && m.status.contains("password"),
            "{}",
            m.status
        );
        m.password = "sesame".into();
        assert_eq!(m.hosting().access, Access::Password("sesame".into()));
        for (typed, want) in [("75", 75), ("0", 75), ("", 75)] {
            m.set(Act::Type(Field::Kills));
            m.number = typed.into();
            m.stop_typing();
            assert_eq!(m.rules.team_kills, want, "{typed:?}");
        }
    }

    #[test]
    fn the_screen_shows_what_the_settings_need() {
        let mut app = App::new();
        app.insert_resource(menu())
            .insert_resource(crate::sim::Level::Range.build())
            .init_resource::<Player>()
            .init_resource::<Controls>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_message::<KeyboardInput>()
            .add_systems(Startup, setup)
            .add_systems(Update, update);
        app.update();
        let click = |app: &mut App, act: Act| {
            let world = app.world_mut();
            let mut buttons = world.query::<(Entity, &HostBtn)>();
            let button = buttons.iter(world).find(|(_, b)| b.0 == act).unwrap().0;
            world.entity_mut(button).insert(hud_style::Pressed);
            app.update();
            app.world_mut()
                .entity_mut(button)
                .remove::<hud_style::Pressed>();
        };
        let shown = |app: &mut App, part: Part| {
            let world = app.world_mut();
            let mut parts = world.query::<(&Part, &Node)>();
            parts
                .iter(world)
                .find(|(p, _)| **p == part)
                .is_some_and(|(_, node)| node.display == Display::Flex)
        };
        assert!(shown(&mut app, Part::Deathmatch) && !shown(&mut app, Part::Team));
        assert!(!shown(&mut app, Part::Code) && !shown(&mut app, Part::Running));
        assert!(!shown(&mut app, Part::Page(Page::World)));
        click(&mut app, Act::Page(Page::World));
        assert!(shown(&mut app, Part::Page(Page::World)));
        assert!(!shown(&mut app, Part::Page(Page::Server)));
        click(&mut app, Act::Mode(GameMode::Team));
        click(&mut app, Act::Privacy(Privacy::Invite));
        assert!(!shown(&mut app, Part::Deathmatch) && shown(&mut app, Part::Team));
        assert!(shown(&mut app, Part::Code));
        click(&mut app, Act::Internet);
        let m = app.world().resource::<HostMenu>();
        assert!(m.running.is_none() && m.status.contains("work in progress"));
        click(&mut app, Act::Back);
        assert!(!app.world().resource::<HostMenu>().open);
    }
}
