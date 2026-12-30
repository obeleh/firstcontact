//! In-game Server Controls menu for server admins (Issues #93, #109).
//!
//! Opened with `F5` during a live server session. Until the server confirms
//! admin rights it asks for the admin password (default `admin`) and sends
//! `/login`. Admins see the current map, mode, match phase and player counts,
//! with buttons to force start/restart/end the match (#35), add or remove
//! bots (#59), pick a map from a list (#92), kick players and change the
//! admin password. Disruptive actions need a second click. Every server action
//! is a server command, so the server enforces permissions.
//!
//! Online, admins can toggle diagnostics and calibration. Inspection also
//! requires password verification on the current connection. Offline, F5
//! offers reveal, calibration and range reset.

use super::{Controls, browser, hud_style, pick_list, scene, settings};
use crate::client::hud_style::Button;
use crate::net::radar::{EnemyMap, Sense};
use crate::net::respawns::{self, Respawns};
use crate::net::{self, Match, Phase, Score};
use crate::sim::tuning::{Knob, Tuning};
use crate::sim::{Player, Range};
use crate::weather::{self, Atmosphere, Environment, TIME_STEP, TimeOfDay, Weather};
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use std::time::{Duration, Instant};

const MODES: [(&str, &str); 5] = [
    ("deathmatch", "Deathmatch"),
    ("team", "Team Deathmatch"),
    ("elimination", "Elimination"),
    ("capture", "Capture"),
    ("snd", "Search & Destroy"),
];
/// Player rows the kick list can show.
const ROWS: usize = 12;
const PASSWORD_LIMIT: usize = 64;
/// Skill of an added bot unless the admin picks another, as with `--bots`.
const DEFAULT_BOT_SKILL: u8 = 3;
/// The freeze times F5 offers; `/freeze` takes any up to the server's limit.
const FREEZE_CHOICES: [u8; 5] = [0, 5, 10, 15, 20];
/// The deathmatch time limits F5 offers, in minutes; 0 for none (#360).
const TIME_LIMIT_CHOICES: [u8; 4] = [5, 10, 15, 0];
const TEAM_TIME_CHOICES: [u8; 3] = [5, 10, 15];
const TEAM_KILL_CHOICES: [u8; 3] = [15, 30, 50];
/// The server drops a command within a second of the last one. Quick presses
/// of the clock's arrows add up and go out as one command this far apart.
const ORDER_GAP: Duration = Duration::from_millis(1100);
/// Times a time of day or a tuning is sent before the menu gives up on it.
const TIME_SENDS: u8 = 3;

/// The menu's pages: running the match, where and when it is played, and
/// testing the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Match,
    World,
    Diagnostics,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdminAction {
    Tab(Tab),
    /// Move a tuned value one step down or up.
    Less(Knob),
    More(Knob),
    /// Open or close a tuned value for typing.
    Type(Knob),
    ResetTuning,
    /// Draw bullet impacts in red.
    RedImpacts,
    /// This admin's own ammunition and utility never run out.
    Endless,
    Heal,
    MatchStart,
    Iff(net::Iff),
    /// Tick or clear one way the minimap learns of enemies.
    Sense(Sense),
    /// Tick or clear them all.
    Senses(bool),
    TimeOfDay(TimeOfDay),
    /// Move the clock one step back or on through the day.
    Earlier,
    Later,
    /// Open or close the clock for typing a time.
    Clock,
    /// The sun where the time of day puts it.
    SunAuto,
    /// Turn the sun one step back or on, clockwise on the minimap.
    SunBack,
    SunOn,
    /// Open or close the sun's direction for typing.
    SunDegrees,
    Weather(Weather),
    /// Seconds of freeze time at the start of each round (#257).
    Freeze(u8),
    /// Pick how respawns are limited.
    Respawns(Respawns),
    /// One respawn fewer or more.
    LessRespawns,
    MoreRespawns,
    /// Open or close the number of respawns for typing.
    RespawnCount,
    /// Minutes a deathmatch lasts, 0 for no limit (#360).
    TimeLimit(u8),
    TeamTime(u8),
    TeamKills(u8),
    /// Open or close the field for a winning score of the admin's own (#641).
    CustomKills,
    MatchRestart,
    MatchEnd,
    AddBot,
    /// Pick the skill, 1 to 5, the next added bot plays at.
    Skill(u8),
    RemoveBot,
    RemoveAllBots,
    PickMode(&'static str),
    Pick(usize),
    /// Go to the picked map, mode or both, in one restart.
    Switch,
    EditMap,
    Kick(usize),
    Login,
    Logout,
    Password,
    Close,
    /// Hide the left-side undergrowth and show distance markers (offline).
    Reveal,
    /// Draw the last shot's path and, for admins, the damage volumes.
    Inspect,
    Diagnostics,
    /// Shoot without recoil.
    Calibration,
    /// Fly through walls to inspect the map, unseen and unharmed (#616).
    Noclip,
    /// Return dummies, ammunition and position to the spawn state (offline).
    ResetRange,
}

// Offline and online tools overlap at noclip and calibration.
const TOOLS: [AdminAction; 7] = [
    AdminAction::Reveal,
    AdminAction::ResetRange,
    AdminAction::Noclip,
    AdminAction::Calibration,
    AdminAction::RedImpacts,
    AdminAction::Diagnostics,
    AdminAction::Inspect,
];

/// Diagnostic options shown with a box to tick.
const CHECKS: [AdminAction; 3] = [
    AdminAction::RedImpacts,
    AdminAction::Endless,
    AdminAction::Heal,
];

pub fn tools(offline: bool, admin: bool) -> &'static [AdminAction] {
    match (offline, admin) {
        (true, _) => &TOOLS[..5],
        (false, true) => &TOOLS[2..],
        (false, false) => &[],
    }
}

/// Use a range tool the session may use. Returns what the menu says about it.
pub(super) fn use_tool(
    action: AdminAction,
    offline: bool,
    admin: bool,
    can_inspect: bool,
    map: &mut Range,
    p: &mut Player,
    c: &mut Controls,
) -> Option<String> {
    if !tools(offline, admin).contains(&action) {
        return None;
    }
    let on = |on: bool| if on { "on" } else { "off" };
    Some(match action {
        AdminAction::Reveal => {
            c.reveal = !c.reveal;
            format!("Reveal soldiers {}.", on(c.reveal))
        }
        AdminAction::Diagnostics => {
            c.diagnostics = !c.diagnostics;
            format!("Diagnostics information {}.", on(c.diagnostics))
        }
        AdminAction::RedImpacts => {
            c.red_impacts = !c.red_impacts;
            format!("Red bullet impacts {}.", on(c.red_impacts))
        }
        AdminAction::Inspect if !can_inspect => {
            "Enter /login <password> in the console to unlock shot inspection.".into()
        }
        AdminAction::Inspect => {
            c.debug = !c.debug;
            format!("Inspect last shot {}.", on(c.debug))
        }
        AdminAction::Calibration => {
            p.calibration = !p.calibration;
            p.recoil = 0.;
            p.kick = 0.;
            format!(
                "Calibration {}: recoil is {}.",
                on(p.calibration),
                on(!p.calibration)
            )
        }
        AdminAction::Noclip => set_noclip(c, !c.noclip),
        AdminAction::ResetRange => {
            map.2 = default();
            *p = map.3.spawn(0);
            *c = Controls {
                active: true,
                ..default()
            };
            "Range reset.".into()
        }
        _ => return None,
    })
}

fn set_noclip(c: &mut Controls, enabled: bool) -> String {
    c.noclip = enabled;
    if enabled {
        "Noclip on. Fly with WASD where you look, Space up, Z down, Shift fast. \
         Nobody sees you, and you cannot fire."
            .into()
    } else {
        "Noclip off.".into()
    }
}

/// Like F5, flight is requested on each movement input. The server still
/// checks admin status on every input, including after a privilege change.
pub(super) fn noclip_command(c: &mut Controls, admin: bool, line: &str) -> Option<String> {
    let mut words = line.split_whitespace();
    if words.next() != Some("/noclip") {
        return None;
    }
    if !tools(false, admin).contains(&AdminAction::Noclip) {
        return Some("Only server admins can use noclip.".into());
    }
    let enabled = match (words.next(), words.next()) {
        (None, None) => !c.noclip,
        (Some("on"), None) => true,
        (Some("off"), None) => false,
        _ => return Some("Usage: /noclip [on|off]".into()),
    };
    Some(set_noclip(c, enabled))
}

/// Turn off what this session may no longer use, as when an admin signs out.
pub(super) fn revoke(offline: bool, admin: bool, p: &mut Player, c: &mut Controls) {
    let allowed = tools(offline, admin);
    c.reveal &= allowed.contains(&AdminAction::Reveal);
    c.diagnostics &= allowed.contains(&AdminAction::Diagnostics);
    c.debug &= allowed.contains(&AdminAction::Inspect);
    c.red_impacts &= allowed.contains(&AdminAction::RedImpacts);
    p.calibration &= allowed.contains(&AdminAction::Calibration);
    c.noclip &= allowed.contains(&AdminAction::Noclip);
}

impl AdminAction {
    pub fn is_disruptive(self) -> bool {
        matches!(
            self,
            Self::MatchRestart | Self::MatchEnd | Self::Switch | Self::Kick(_) | Self::Logout
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Tab(Tab::Match) => "Match",
            Self::Tab(Tab::World) => "Map, Mode & Environment",
            Self::Tab(Tab::Diagnostics) => "Diagnostics",
            Self::Type(knob) => knob.label(),
            Self::ResetTuning => "Reset to Defaults",
            Self::RedImpacts => "Red Bullet Impacts",
            Self::Endless => "Infinite Ammo",
            Self::Heal => "Heal Player",
            Self::TimeOfDay(time) => time.label(),
            Self::Earlier | Self::Less(_) | Self::LessRespawns => "<<",
            Self::Later | Self::More(_) | Self::MoreRespawns => ">>",
            Self::Respawns(rule) => rule.label(),
            Self::RespawnCount => "Respawns",
            Self::Clock => "Clock",
            Self::SunAuto => "Auto",
            Self::SunBack => "<<",
            Self::SunOn => ">>",
            Self::SunDegrees => "Sun direction",
            Self::Weather(weather) => weather.label(),
            Self::Iff(mode) => mode.label(),
            Self::Sense(sense) => sense.label(),
            Self::Senses(true) => "All ON",
            Self::Senses(false) => "All OFF",
            Self::Freeze(0) => "Off",
            Self::Freeze(5) => "5s",
            Self::Freeze(10) => "10s",
            Self::Freeze(15) => "15s",
            Self::Freeze(_) => "20s",
            Self::TimeLimit(5) | Self::TeamTime(5) => "5 min",
            Self::TimeLimit(10) | Self::TeamTime(10) => "10 min",
            Self::TimeLimit(15) | Self::TeamTime(15) => "15 min",
            Self::TimeLimit(_) => "No limit",
            Self::TeamTime(_) => "Time limit",
            Self::TeamKills(15) => "15 kills",
            Self::TeamKills(30) => "30 kills",
            Self::TeamKills(50) => "50 kills",
            Self::TeamKills(_) => "Kill limit",
            Self::CustomKills => "Custom",
            Self::MatchStart => "Force Start",
            Self::MatchRestart => "Restart Round",
            Self::MatchEnd => "End Match",
            Self::AddBot => "+ Add Bot",
            Self::Skill(1) => "1",
            Self::Skill(2) => "2",
            Self::Skill(3) => "3",
            Self::Skill(4) => "4",
            Self::Skill(_) => "5",
            Self::RemoveBot => "- Remove Bot",
            Self::RemoveAllBots => "Remove All Bots",
            Self::PickMode(slug) => MODES
                .iter()
                .find(|(s, _)| *s == slug)
                .map_or(slug, |(_, label)| *label),
            Self::Pick(_) => "Pick map",
            Self::Switch => "Apply Map & Mode",
            Self::EditMap => "Toggle Edit (F7)",
            Self::Kick(_) => "Kick",
            Self::Login => "Log In",
            Self::Logout => "Sign Out",
            Self::Password => "Change Password",
            Self::Close => "Close (Esc)",
            Self::Reveal => "Reveal Soldiers",
            Self::Inspect => "Inspect Last Shot (I)",
            Self::Diagnostics => "Diagnostics Information",
            Self::Calibration => "Toggle Calibration",
            Self::Noclip => "Toggle Noclip",
            Self::ResetRange => "Reset Range",
        }
    }
}

/// The text field the keyboard types into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Field {
    Login,
    NewPassword,
    /// A team deathmatch winning score, in digits (#641).
    WinningScore,
    /// A number of respawns.
    Respawns,
    /// A time of day, as `14:30`.
    Time,
    /// The bearing the sun shines from.
    Sun,
    /// A tuned value, as `16.5`.
    Knob(Knob),
}

impl Field {
    /// Whether `c` may be typed into this field.
    fn takes(self, c: char) -> bool {
        match self {
            Self::WinningScore | Self::Respawns | Self::Sun => c.is_ascii_digit(),
            Self::Time => c.is_ascii_digit() || c == ':',
            Self::Knob(_) => c.is_ascii_digit() || c == '.',
            Self::Login | Self::NewPassword => c.is_ascii_graphic(),
        }
    }

    /// The most characters this field holds.
    fn limit(self) -> usize {
        match self {
            Self::WinningScore => net::TEAM_KILLS_MAX.to_string().len(),
            Self::Respawns => respawns::MAX.to_string().len(),
            Self::Sun => "360".len(),
            Self::Time | Self::Knob(_) => "00:00".len(),
            Self::Login | Self::NewPassword => PASSWORD_LIMIT,
        }
    }
}

/// Tuned values on their way to the server.
struct PendingTuning {
    tuning: Tuning,
    sends: u8,
}

/// A one-off test order, waiting for the server to take another command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TestOrder {
    Endless(bool),
    Heal,
}

/// What the minimap should show, on its way to the server.
struct PendingMinimap {
    shown: EnemyMap,
    sends: u8,
}

/// Respawns and the sun's direction where there is no server to keep them.
#[derive(Resource, Default)]
pub(super) struct Offline {
    respawns: Respawns,
    used: u8,
    pub sun: Option<u16>,
}

impl Offline {
    /// How often the player may still come back, `None` for no limit.
    pub fn left(&self) -> Option<u8> {
        match self.respawns {
            Respawns::Unlimited => None,
            rule => Some(rule.count().unwrap_or(0).saturating_sub(self.used)),
        }
    }

    pub fn spend(&mut self) {
        self.used = self.used.saturating_add(1);
    }

    /// The range starts over, with every respawn back.
    pub fn restart(&mut self) {
        self.used = 0;
    }
}

/// A respawn rule on its way to the server.
struct PendingRespawns {
    rule: Respawns,
    sends: u8,
}

/// A sun direction on its way to the server; `None` is Auto.
struct PendingSun {
    sun: Option<u16>,
    sends: u8,
}

/// A time of day on its way to the server.
struct PendingTime {
    time: TimeOfDay,
    sends: u8,
}

#[derive(Resource, Default)]
pub(super) struct ServerControls {
    pub open: bool,
    pub tab: Tab,
    pub pending_confirm: Option<AdminAction>,
    pub feedback: String,
    /// The mode picked in the list, if it differs from the current one.
    pub mode_choice: Option<&'static str>,
    /// The map picked in the list, if it differs from the current one.
    pub choice: Option<String>,
    maps: Vec<String>,
    /// Player ids behind the kick rows, top to bottom.
    pub roster: Vec<(u64, String)>,
    /// Whether the new-password field is showing.
    pub changing: bool,
    /// Whether the custom winning score field is showing (#641).
    pub scoring: bool,
    /// Whether the clock takes a typed time.
    timing: bool,
    /// The server's time of day, and the one asked of it.
    live_time: TimeOfDay,
    pending_time: Option<PendingTime>,
    /// Whether the sun's direction is being typed.
    aiming: bool,
    /// The server's sun direction, where the time of day alone puts the sun,
    /// and what was asked of the server.
    live_sun: Option<u16>,
    auto_sun: u16,
    pending_sun: Option<PendingSun>,
    /// What the server's minimap shows, and what was asked of it.
    live_minimap: EnemyMap,
    pending_minimap: Option<PendingMinimap>,
    /// The respawn rule in force, the mode it is played in, and what was
    /// asked of the server.
    live_respawns: Respawns,
    live_mode: net::GameMode,
    pending_respawns: Option<PendingRespawns>,
    /// Whether the number of respawns is being typed.
    counting: bool,
    /// The tuned value being typed.
    tuned: Option<Knob>,
    /// The tuning and endless ammunition in force, and what was asked.
    live_tuning: Tuning,
    live_endless: bool,
    pending_tuning: Option<PendingTuning>,
    tests: std::collections::VecDeque<TestOrder>,
    /// When the last command went out.
    last_order: Option<Instant>,
    pub typed: String,
    /// Skill picked for the next added bot, if not the default.
    pub bot_skill: Option<u8>,
    /// The admin grant last seen on this connection, `None` while offline.
    pub granted: Option<bool>,
    /// Console lines printed before the last `/login`, until its answer arrives.
    pub waiting: Option<u64>,
    /// A password was sent on this connection.
    pub password_sent: bool,
}

impl ServerControls {
    /// Keep a pending choice by slug when the live list changes order.
    fn sync_maps(&mut self, maps: &[String], current: &str) -> bool {
        if self
            .choice
            .as_ref()
            .is_some_and(|s| s == current || !maps.contains(s))
        {
            let running = self.choice.take().as_deref() == Some(current);
            if self.pending_confirm == Some(AdminAction::Switch) {
                self.pending_confirm = None;
                self.feedback.clear();
            }
            if running {
                self.describe_running(&super::match_lobby::map_label(current));
            }
        }
        if self.maps == maps {
            return false;
        }
        self.maps = maps.to_vec();
        true
    }

    /// Close every open text field.
    fn stop_typing(&mut self) {
        self.changing = false;
        self.scoring = false;
        self.timing = false;
        self.aiming = false;
        self.counting = false;
        self.tuned = None;
        self.typed.clear();
    }

    /// The picked map or mode, `name`, is the one in force.
    fn describe_running(&mut self, name: &str) {
        if self.choice.is_some() || self.mode_choice.is_some() {
            self.describe_switch();
        } else {
            self.feedback = format!("{name} is running.");
        }
    }

    /// Say what `Apply Map & Mode` would now do.
    fn describe_switch(&mut self) {
        let mode = self
            .mode_choice
            .map(|slug| AdminAction::PickMode(slug).label().to_owned());
        let map = self
            .choice
            .as_deref()
            .map(|slug| super::match_lobby::map_label(slug).to_string());
        let picked: Vec<_> = [map, mode].into_iter().flatten().collect();
        self.feedback = format!(
            "Picked {}. '{}' changes to it in one restart.",
            picked.join(" with "),
            AdminAction::Switch.label()
        );
    }

    /// Handle a button. Disruptive actions need a second click; returns the
    /// server command to send, if any.
    pub fn trigger(&mut self, action: AdminAction) -> Option<String> {
        if action.is_disruptive() && self.pending_confirm != Some(action) {
            self.pending_confirm = Some(action);
            self.feedback = format!("Click '{}' again to confirm.", action.label());
            return None;
        }
        self.pending_confirm = None;
        let command = match action {
            AdminAction::Close => {
                self.open = false;
                return None;
            }
            AdminAction::PickMode(slug) => {
                self.mode_choice = Some(slug);
                self.describe_switch();
                return None;
            }
            AdminAction::Tab(tab) => {
                self.tab = tab;
                self.stop_typing();
                return None;
            }
            AdminAction::Less(knob) | AdminAction::More(knob) => {
                self.stop_typing();
                let more = action == AdminAction::More(knob);
                self.ask_tuning(self.shown_tuning().stepped(knob, more), knob);
                return None;
            }
            AdminAction::Type(knob) => {
                let open = self.tuned != Some(knob);
                self.stop_typing();
                if open {
                    self.tuned = Some(knob);
                    self.feedback = format!("Type a value for {} and press Enter.", knob.label());
                }
                return None;
            }
            AdminAction::ResetTuning => {
                self.stop_typing();
                self.feedback = "Back to the normal values.".into();
                self.pending_tuning = Some(PendingTuning {
                    tuning: Tuning::default(),
                    sends: 0,
                });
                return None;
            }
            AdminAction::Endless => {
                // The newest order counts, so quick clicks still toggle.
                let on = self
                    .tests
                    .iter()
                    .rev()
                    .find_map(|order| match order {
                        TestOrder::Endless(on) => Some(*on),
                        TestOrder::Heal => None,
                    })
                    .unwrap_or(self.live_endless);
                self.tests.retain(|order| *order == TestOrder::Heal);
                self.tests.push_back(TestOrder::Endless(!on));
                self.feedback = format!("Infinite ammo {}.", if on { "off" } else { "on" });
                return None;
            }
            AdminAction::Heal => {
                if !self.tests.contains(&TestOrder::Heal) {
                    self.tests.push_back(TestOrder::Heal);
                }
                self.feedback = "Restoring your health.".into();
                return None;
            }
            AdminAction::Pick(index) => {
                self.choice = Some(self.maps.get(index)?.clone());
                self.describe_switch();
                return None;
            }
            AdminAction::Password => {
                let open = !self.changing;
                self.stop_typing();
                self.changing = open;
                return None;
            }
            AdminAction::CustomKills => {
                let open = !self.scoring;
                self.stop_typing();
                self.scoring = open;
                if self.scoring {
                    self.feedback = format!(
                        "Type a winning score from 1 to {} and press Enter.",
                        net::TEAM_KILLS_MAX
                    );
                }
                return None;
            }
            AdminAction::Login => return self.submit(Field::Login),
            AdminAction::EditMap => "/edit".into(),
            AdminAction::Switch => match (&self.choice, self.mode_choice) {
                (Some(map), Some(mode)) => format!("/map {map} {mode}"),
                (Some(map), None) => format!("/map {map}"),
                (None, Some(mode)) => format!("/mode {mode}"),
                (None, None) => {
                    self.feedback = "Pick another map or mode in the lists first.".into();
                    return None;
                }
            },
            AdminAction::Kick(row) => {
                let (id, _) = self.roster.get(row)?;
                format!("/kick {id}")
            }
            AdminAction::Logout => "/logout".into(),
            AdminAction::TimeOfDay(time) => {
                // Sent at once here, and again by the clock if it is dropped.
                self.pending_time = Some(PendingTime { time, sends: 1 });
                format!("/time {}", time.name().to_ascii_lowercase())
            }
            AdminAction::Earlier | AdminAction::Later => {
                let change = if action == AdminAction::Later {
                    TIME_STEP
                } else {
                    -TIME_STEP
                };
                if self.timing {
                    self.timing = false;
                    self.typed.clear();
                }
                self.ask_time(self.shown_time().stepped(change));
                return None;
            }
            AdminAction::Clock => {
                let open = !self.timing;
                self.stop_typing();
                self.timing = open;
                if self.timing {
                    self.feedback = "Type a time such as 14:30 and press Enter.".into();
                }
                return None;
            }
            AdminAction::SunAuto => {
                self.stop_typing();
                self.ask_sun(None);
                return None;
            }
            AdminAction::SunBack | AdminAction::SunOn => {
                self.stop_typing();
                let from = self.shown_sun().unwrap_or(self.auto_sun);
                self.ask_sun(Some(weather::turned(from, action == AdminAction::SunOn)));
                return None;
            }
            AdminAction::SunDegrees => {
                let open = !self.aiming;
                self.stop_typing();
                self.aiming = open;
                if open {
                    self.feedback = "Type 1 to 360 degrees and press Enter. On the minimap, \
                                     90 is right, 180 down and 360 up."
                        .into();
                }
                return None;
            }
            AdminAction::Weather(weather) => format!("/weather {}", weather.slug()),
            AdminAction::Iff(mode) => format!("/iff {}", mode.label()),
            AdminAction::Sense(sense) => {
                self.ask_minimap(self.shown_minimap().toggled(sense));
                return None;
            }
            AdminAction::Senses(on) => {
                self.ask_minimap(if on { EnemyMap::ON } else { EnemyMap::OFF });
                return None;
            }
            AdminAction::Respawns(rule) => {
                // The one in force keeps its number.
                if !rule.fits(self.live_mode) {
                    self.feedback = format!("{} has no such respawns.", self.live_mode.label());
                } else if !rule.same_kind(self.shown_respawns()) {
                    self.stop_typing();
                    self.ask_respawns(rule);
                }
                return None;
            }
            AdminAction::LessRespawns | AdminAction::MoreRespawns => {
                let rule = self.shown_respawns();
                // Greyed out without a number to change.
                let n = rule.count()?;
                self.stop_typing();
                self.ask_respawns(rule.with_count(if action == AdminAction::MoreRespawns {
                    n.saturating_add(1)
                } else {
                    n.saturating_sub(1)
                }));
                return None;
            }
            AdminAction::RespawnCount => {
                self.shown_respawns().count()?;
                let open = !self.counting;
                self.stop_typing();
                self.counting = open;
                if open {
                    self.feedback = format!(
                        "Type a number of respawns from 1 to {} and press Enter.",
                        respawns::MAX
                    );
                }
                return None;
            }
            AdminAction::Freeze(seconds) => format!("/freeze {seconds}"),
            AdminAction::TimeLimit(0) => "/timelimit off".into(),
            AdminAction::TimeLimit(minutes) => format!("/timelimit {minutes}"),
            AdminAction::TeamTime(minutes) => format!("/teamtime {minutes}"),
            AdminAction::TeamKills(kills) => format!("/teamkills {kills}"),
            AdminAction::MatchStart => "/match start".into(),
            AdminAction::MatchRestart => "/match restart".into(),
            AdminAction::MatchEnd => "/match end".into(),
            AdminAction::Skill(skill) => {
                self.bot_skill = Some(skill.clamp(1, 5));
                self.feedback = format!("New bots join at skill {}.", self.bot_skill());
                return None;
            }
            AdminAction::AddBot => format!("/bots add {}", self.bot_skill()),
            AdminAction::RemoveBot => "/bots remove".into(),
            AdminAction::RemoveAllBots => "/bots remove all".into(),
            // Range tools act on this client; see [`use_tool`].
            AdminAction::Reveal
            | AdminAction::RedImpacts
            | AdminAction::Inspect
            | AdminAction::Diagnostics
            | AdminAction::Calibration
            | AdminAction::Noclip
            | AdminAction::ResetRange => return None,
        };
        self.feedback = format!("Sent {command}");
        Some(command)
    }

    /// The time of day the clock shows: the one asked for, else the server's.
    fn shown_time(&self) -> TimeOfDay {
        self.pending_time
            .as_ref()
            .map_or(self.live_time, |pending| pending.time)
    }

    fn ask_time(&mut self, time: TimeOfDay) {
        self.feedback = format!("Setting the time to {}", time.name());
        self.pending_time = Some(PendingTime { time, sends: 0 });
    }

    /// Follow the server's time of day. Returns the command that asks for the
    /// pending one, once the server will take another command.
    fn due_time(&mut self, live: TimeOfDay, now: Instant) -> Option<String> {
        self.live_time = live;
        let pending = self.pending_time.as_mut()?;
        // Wait before looking at the live time too: the last order may still
        // be on its way to change it.
        if self
            .last_order
            .is_some_and(|last| now.duration_since(last) < ORDER_GAP)
        {
            return None;
        }
        if pending.time == live {
            self.pending_time = None;
            return None;
        }
        if pending.sends == TIME_SENDS {
            self.pending_time = None;
            self.feedback = "The server did not change the time.".into();
            return None;
        }
        pending.sends += 1;
        self.last_order = Some(now);
        Some(format!(
            "/time {}",
            pending.time.name().to_ascii_lowercase()
        ))
    }

    /// The sun direction the menu shows: the one asked for, else the server's.
    fn shown_sun(&self) -> Option<u16> {
        self.pending_sun
            .as_ref()
            .map_or(self.live_sun, |pending| pending.sun)
    }

    fn ask_sun(&mut self, sun: Option<u16>) {
        self.feedback = match sun {
            Some(degrees) => format!("Turning the sun to {degrees} degrees."),
            None => "The sun follows the time of day.".into(),
        };
        self.pending_sun = Some(PendingSun { sun, sends: 0 });
    }

    /// Follow the server's sun direction. Returns the command that asks for
    /// the pending one, once the server will take another command.
    fn due_sun(&mut self, live: Option<u16>, now: Instant) -> Option<String> {
        self.live_sun = live;
        let pending = self.pending_sun.as_mut()?;
        if self
            .last_order
            .is_some_and(|last| now.duration_since(last) < ORDER_GAP)
        {
            return None;
        }
        if pending.sun == live {
            self.pending_sun = None;
            return None;
        }
        if pending.sends == TIME_SENDS {
            self.pending_sun = None;
            self.feedback = "The server did not turn the sun.".into();
            return None;
        }
        pending.sends += 1;
        self.last_order = Some(now);
        Some(format!("/sun {}", weather::sun_name(pending.sun)))
    }

    /// Whether a respawn or sun control, which also work offline, is lit.
    /// `None` for every other action.
    fn kept_lit(&self, action: AdminAction) -> Option<bool> {
        Some(match action {
            AdminAction::Respawns(rule) => rule.same_kind(self.shown_respawns()),
            AdminAction::RespawnCount => self.counting,
            AdminAction::LessRespawns | AdminAction::MoreRespawns => false,
            AdminAction::SunAuto => self.shown_sun().is_none(),
            AdminAction::SunDegrees => self.aiming,
            AdminAction::SunBack | AdminAction::SunOn => false,
            _ => return None,
        })
    }

    /// What the sun's direction between its arrows reads: under Auto, where
    /// the time of day puts it.
    fn sun_text(&self) -> String {
        if self.aiming {
            return format!("{}_", self.typed);
        }
        self.shown_sun().unwrap_or(self.auto_sun).to_string()
    }

    /// The respawn rule the menu shows: the one asked for, else the server's,
    /// as the running mode plays it.
    fn shown_respawns(&self) -> Respawns {
        self.pending_respawns
            .as_ref()
            .map_or(self.live_respawns, |pending| pending.rule)
            .in_mode(self.live_mode)
    }

    fn ask_respawns(&mut self, rule: Respawns) {
        self.feedback = format!("Setting respawns to {}.", rule.describe());
        self.pending_respawns = Some(PendingRespawns { rule, sends: 0 });
    }

    /// Follow the server's respawn rule. Returns the command that asks for
    /// the pending one, once the server will take another command.
    fn due_respawns(
        &mut self,
        live: Respawns,
        mode: net::GameMode,
        now: Instant,
    ) -> Option<String> {
        (self.live_respawns, self.live_mode) = (live, mode);
        if self.counting && self.shown_respawns().count().is_none() {
            self.stop_typing();
        }
        let pending = self.pending_respawns.as_mut()?;
        if self
            .last_order
            .is_some_and(|last| now.duration_since(last) < ORDER_GAP)
        {
            return None;
        }
        if pending.rule == live.in_mode(mode) {
            self.pending_respawns = None;
            return None;
        }
        if pending.sends == TIME_SENDS || !pending.rule.fits(mode) {
            self.pending_respawns = None;
            self.feedback = "The server did not change the respawns.".into();
            return None;
        }
        pending.sends += 1;
        self.last_order = Some(now);
        Some(pending.rule.command())
    }

    /// What the field between the respawn arrows reads.
    fn respawns_text(&self) -> String {
        if self.counting {
            return format!("{}_", self.typed);
        }
        match self.shown_respawns() {
            Respawns::Unlimited => "--".into(),
            rule => rule.count().unwrap_or(0).to_string(),
        }
    }

    /// Whether `action` is a respawn control with nothing to do now.
    fn respawns_off(&self, action: AdminAction) -> bool {
        match action {
            AdminAction::Respawns(rule) => !rule.fits(self.live_mode),
            AdminAction::LessRespawns | AdminAction::MoreRespawns | AdminAction::RespawnCount => {
                self.shown_respawns().count().is_none()
            }
            _ => false,
        }
    }

    /// What the minimap boxes show: what was asked for, else the server's.
    fn shown_minimap(&self) -> EnemyMap {
        self.pending_minimap
            .as_ref()
            .map_or(self.live_minimap, |pending| pending.shown)
    }

    fn ask_minimap(&mut self, shown: EnemyMap) {
        self.feedback = format!("Enemies on the minimap: {}", shown.label());
        self.pending_minimap = Some(PendingMinimap { shown, sends: 0 });
    }

    /// Follow what the server's minimap shows. Returns the command that asks
    /// for the pending change, once the server will take another command.
    fn due_minimap(&mut self, live: EnemyMap, now: Instant) -> Option<String> {
        self.live_minimap = live;
        let pending = self.pending_minimap.as_mut()?;
        if self
            .last_order
            .is_some_and(|last| now.duration_since(last) < ORDER_GAP)
        {
            return None;
        }
        if pending.shown == live {
            self.pending_minimap = None;
            return None;
        }
        if pending.sends == TIME_SENDS {
            self.pending_minimap = None;
            self.feedback = "The server did not change the minimap.".into();
            return None;
        }
        pending.sends += 1;
        self.last_order = Some(now);
        Some(format!("/minimap {}", pending.shown.slug()))
    }

    /// The tuned values the menu shows: those asked for, else the server's.
    fn shown_tuning(&self) -> Tuning {
        self.pending_tuning
            .as_ref()
            .map_or(self.live_tuning, |pending| pending.tuning)
    }

    fn ask_tuning(&mut self, tuning: Tuning, knob: Knob) {
        self.feedback = format!("{}: {}", knob.label(), tuning.text(knob));
        self.pending_tuning = Some(PendingTuning { tuning, sends: 0 });
    }

    /// Follow the values in force. Returns the next command that brings the
    /// server to the ones asked for, or a waiting test order, once the server
    /// will take another command.
    fn due_test(&mut self, tuning: Tuning, endless: bool, now: Instant) -> Option<String> {
        (self.live_tuning, self.live_endless) = (tuning, endless);
        if self
            .last_order
            .is_some_and(|last| now.duration_since(last) < ORDER_GAP)
        {
            return None;
        }
        // A test order goes first: it is one press, the values may be many.
        if let Some(order) = self.tests.pop_front() {
            self.last_order = Some(now);
            return Some(match order {
                TestOrder::Endless(true) => "/ammo on".into(),
                TestOrder::Endless(false) => "/ammo off".into(),
                TestOrder::Heal => "/heal".into(),
            });
        }
        let pending = self.pending_tuning.as_mut()?;
        if pending.tuning == tuning {
            self.pending_tuning = None;
            return None;
        }
        if pending.sends == TIME_SENDS {
            self.pending_tuning = None;
            self.feedback = "The server did not change the value.".into();
            return None;
        }
        pending.sends += 1;
        self.last_order = Some(now);
        if pending.tuning == Tuning::default() {
            return Some("/tune reset".into());
        }
        let mut command = String::from("/tune");
        for knob in pending.tuning.changes(tuning) {
            let change = format!(" {}={}", knob.slug(), pending.tuning.number(knob));
            // What does not fit goes out with the next command.
            if command.len() + change.len() <= net::chat::LIMIT {
                command += &change;
            }
        }
        Some(command)
    }

    /// Offline there is no server to ask: the respawn rule and the sun change
    /// at once. There are no teams, as in a deathmatch.
    fn settle_offline(&mut self, offline: &mut Offline) {
        if let Some(pending) = self.pending_respawns.take() {
            if !pending.rule.same_kind(offline.respawns) {
                offline.restart();
            }
            offline.respawns = pending.rule;
        }
        if let Some(pending) = self.pending_sun.take() {
            offline.sun = pending.sun;
        }
        self.live_mode = net::GameMode::Deathmatch;
        (self.live_respawns, self.live_sun) = (offline.respawns, offline.sun);
    }

    /// Offline there is no server to ask: change the player at once.
    fn test_offline(&mut self, p: &mut Player) {
        if let Some(pending) = self.pending_tuning.take() {
            p.tuning = pending.tuning;
        }
        for order in self.tests.drain(..) {
            match order {
                TestOrder::Endless(on) => p.endless = on,
                TestOrder::Heal => {
                    p.health.restore();
                }
            }
        }
        (self.live_tuning, self.live_endless) = (p.tuning, p.endless);
    }

    /// What a tuned value between its arrows reads.
    fn knob_text(&self, knob: Knob) -> String {
        if self.tuned == Some(knob) {
            return format!("{}_", self.typed);
        }
        self.shown_tuning().text(knob)
    }

    /// What the clock between the arrows reads.
    fn clock_text(&self) -> String {
        if self.timing {
            return format!("{}_", self.typed);
        }
        self.shown_time()
            .minutes()
            .map_or("--:--".into(), |m| TimeOfDay::At(m).name())
    }

    /// Send what was typed into `field`.
    fn submit(&mut self, field: Field) -> Option<String> {
        let typed = std::mem::take(&mut self.typed);
        if typed.is_empty() {
            return None;
        }
        Some(match field {
            Field::Login => {
                self.feedback = "Checking password...".into();
                format!("/login {typed}")
            }
            Field::NewPassword => {
                self.changing = false;
                self.feedback = "Saving new password...".into();
                format!("/password {typed}")
            }
            Field::Time => {
                match TimeOfDay::parse(&typed) {
                    Some(time) => {
                        self.timing = false;
                        self.ask_time(time);
                    }
                    None => {
                        self.feedback = "A time runs from 00:00 to 23:59, such as 14:30.".into();
                    }
                }
                return None;
            }
            Field::Sun => {
                match weather::parse_sun(&typed) {
                    Some(sun) => {
                        self.aiming = false;
                        self.ask_sun(sun);
                    }
                    None => {
                        self.feedback = "A direction is a whole number from 1 to 360.".into();
                    }
                }
                return None;
            }
            Field::Respawns => {
                match typed.parse() {
                    Ok(n @ 1..=respawns::MAX) => {
                        self.counting = false;
                        self.ask_respawns(self.shown_respawns().with_count(n));
                    }
                    _ => {
                        self.feedback =
                            format!("Respawns are a whole number from 1 to {}.", respawns::MAX);
                    }
                }
                return None;
            }
            Field::Knob(knob) => {
                match self.shown_tuning().with(knob, &typed) {
                    Ok(tuning) => {
                        self.tuned = None;
                        self.ask_tuning(tuning, knob);
                    }
                    Err(why) => self.feedback = why,
                }
                return None;
            }
            Field::WinningScore => match typed.parse::<u32>() {
                Ok(kills @ 1..) if kills <= net::TEAM_KILLS_MAX => {
                    self.scoring = false;
                    let command = format!("/teamkills {kills}");
                    self.feedback = format!("Sent {command}");
                    command
                }
                _ => {
                    self.feedback = format!(
                        "A winning score is a whole number from 1 to {}.",
                        net::TEAM_KILLS_MAX
                    );
                    return None;
                }
            },
        })
    }

    /// Follow the server's admin grant for this connection. The server keeps
    /// the grant until the connection ends, so the menu asks for the password
    /// only while it is missing. `latest` is the newest console line.
    /// `lobby` says the connection joined through a lobby account, whose
    /// signed ticket may carry the grant.
    pub fn observe(&mut self, admin: bool, lobby: bool, printed: u64, latest: Option<&str>) {
        if self.granted != Some(admin) {
            if admin && lobby && !self.password_sent {
                self.feedback = "Admin access comes from your lobby account.".into();
            } else if self.granted.is_some() {
                self.feedback = if admin {
                    "Admin access granted until you disconnect.".into()
                } else {
                    "Signed out. Log in again to use the controls.".into()
                };
            }
            self.granted = Some(admin);
            self.waiting = None;
        } else if let Some(before) = self.waiting
            && printed > before
            && !admin
        {
            self.feedback = latest.unwrap_or_default().to_owned();
            self.waiting = None;
        }
    }

    /// Skill the next added bot plays at, 1 (easiest) to 5 (hardest).
    pub fn bot_skill(&self) -> u8 {
        self.bot_skill.unwrap_or(DEFAULT_BOT_SKILL)
    }

    fn field(&self, admin: bool) -> Option<Field> {
        match (admin, self.changing, self.scoring) {
            (false, _, _) => Some(Field::Login),
            (true, true, _) => Some(Field::NewPassword),
            (true, false, true) => Some(Field::WinningScore),
            (true, false, false) if self.timing => Some(Field::Time),
            (true, false, false) if self.aiming => Some(Field::Sun),
            (true, false, false) if self.counting => Some(Field::Respawns),
            (true, false, false) => self.tuned.map(Field::Knob),
        }
    }
}

#[derive(Component)]
pub(super) struct Root;
#[derive(Component)]
pub(super) struct LoginView;
#[derive(Component)]
pub(super) struct AdminView;
#[derive(Component)]
pub(super) struct LimitsView(net::GameMode);

fn show_limits(mode: net::GameMode, panels: &mut Query<(&LimitsView, &mut Node)>) {
    for (view, mut panel) in panels {
        panel.display = if view.0 == mode {
            Display::Flex
        } else {
            Display::None
        };
    }
}

/// Force Start, Restart Round, End Match and their headings: only a mode with
/// rounds can use them (#468).
#[derive(Component)]
pub(super) struct RoundControl;
/// Says why the round buttons are missing in a deathmatch.
#[derive(Component)]
pub(super) struct NoRoundsNote;

/// Whether the server plays rounds that `/match` can start, restart or end.
/// A deathmatch has none.
pub fn has_rounds(game: Option<&Match>) -> bool {
    game.is_some_and(|g| g.mode != net::GameMode::Deathmatch)
}

pub(super) fn round_controls_view(
    link: Option<Res<net::Client>>,
    mut controls: Query<&mut Node, With<RoundControl>>,
    mut note: Single<&mut Node, (With<NoRoundsNote>, Without<RoundControl>)>,
) {
    let rounds = has_rounds(link.as_ref().and_then(|link| link.game()).as_ref());
    let (shown, hidden) = if rounds {
        (Display::Flex, Display::None)
    } else {
        (Display::None, Display::Flex)
    };
    for mut node in &mut controls {
        node.display = shown;
    }
    note.display = hidden;
}

#[derive(Component)]
pub(super) struct ToolsView;
/// The settings of a match that also work without a server.
#[derive(Component)]
pub(super) struct OfflineView;
#[derive(Component)]
pub(super) struct TabBar;
#[derive(Component)]
pub(super) struct KnobText(Knob);
/// The box before a diagnostic option, ticked while it is on.
#[derive(Component)]
pub(super) struct CheckText(AdminAction);
#[derive(Component)]
pub(super) struct Title;
#[derive(Component)]
pub(super) struct StatusText;
#[derive(Component)]
pub(super) struct StatusDetail;
#[derive(Component)]
pub(super) struct FeedbackText;
#[derive(Component)]
pub(super) struct FieldText(Field);
/// A page of the admin view.
#[derive(Component)]
pub(super) struct Page(Tab);
#[derive(Component)]
pub(super) struct MapList;
#[derive(Component)]
pub(super) struct PlayersLabel;
#[derive(Component)]
pub(super) struct SkillText;
#[derive(Component)]
pub(super) struct ClockText;
#[derive(Component)]
pub(super) struct SunText;
#[derive(Component)]
pub(super) struct RespawnsText;
#[derive(Component)]
pub(super) struct LoginHint;
#[derive(Component)]
pub(super) struct PlayerRow(usize);
#[derive(Component)]
pub(super) struct PlayerName(usize);
#[derive(Component)]
pub(super) struct ControlBtn(AdminAction);

/// The F5 header: what runs and how far the match is, then who is on and
/// how the match is set up.
pub fn header(map_name: &str, game: Option<Match>, scores: &[Score], iff: net::Iff) -> [String; 2] {
    let humans = scores.iter().filter(|s| !s.bot).count();
    let bots = scores.iter().filter(|s| s.bot).count();
    let (mode, phase) = match game {
        None => ("Deathmatch", "Live".to_owned()),
        Some(g) => (
            g.mode.label(),
            match g.phase {
                Phase::Warmup => "Warmup".into(),
                Phase::Countdown => format!("Countdown 0:{:02}", g.seconds),
                Phase::Live => format!("Live {}:{:02}", g.seconds / 60, g.seconds % 60),
                Phase::Over(Some(t)) => format!("Over, {} wins", t.name()),
                Phase::Over(None) => "Over, draw".into(),
            },
        ),
    };
    let count = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    let mut setup = format!(
        "{}   |   {}   |   IFF {}",
        count(humans, "player"),
        count(bots, "bot"),
        iff.label()
    );
    if let Some(g) = game {
        setup += &format!("   |   Freeze {}s", g.freeze);
    }
    [
        format!("{map_name}   |   {mode}   |   {phase}").to_uppercase(),
        setup,
    ]
}

/// Whether `action` is the setting in force, so its button shows lit.
fn selected(
    action: AdminAction,
    game: Option<&Match>,
    iff: net::Iff,
    enemy_map: EnemyMap,
    skill: u8,
    environment: Environment,
) -> bool {
    match action {
        AdminAction::TimeOfDay(time) => time == environment.time,
        AdminAction::Clock => matches!(environment.time, TimeOfDay::At(_)),
        AdminAction::Weather(weather) => weather == environment.weather,
        AdminAction::Skill(level) => level == skill,
        AdminAction::Iff(mode) => mode == iff,
        AdminAction::Sense(sense) => enemy_map.has(sense),
        AdminAction::Freeze(seconds) => game.is_some_and(|g| g.freeze == seconds),
        AdminAction::TeamKills(kills) => {
            game.is_some_and(|g| g.mode == net::GameMode::Team && g.limit == i32::from(kills))
        }
        // Lit while a score of the admin's own is in force.
        AdminAction::CustomKills => game.is_some_and(|g| {
            g.mode == net::GameMode::Team
                && !TEAM_KILL_CHOICES.iter().any(|&k| g.limit == i32::from(k))
        }),
        _ => false,
    }
}

/// Longest player name a kick row shows before it is cut short.
const NAME_CHARS: usize = 28;

/// A kick row's name, cut short so the Kick button stays in line with it.
fn roster_name(name: &str, id: u64) -> String {
    let name = if name.chars().count() > NAME_CHARS {
        let cut: String = name.chars().take(NAME_CHARS - 3).collect();
        format!("{cut}...")
    } else {
        name.to_owned()
    };
    format!("{name}  (id {id})")
}

pub(super) fn label(text: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    )
}

/// How to get admin rights without the password, for the login view.
fn login_hint(lobby: bool) -> &'static str {
    if lobby {
        "Your lobby account is not on this server's admin list."
    } else {
        "Playing as a guest. If your email is on this server's admin list, sign in at \
         firstcontact.kubemaster.com and join from the server list to skip the password."
    }
}

const BUTTON_BACKGROUND: Color = hud_style::MENU_BUTTON;
/// The setting in force, or a range tool that is on.
const LIT: Color = Color::srgba(0.55, 0.42, 0.12, 0.96);
/// A disruptive action waiting for its confirming second click.
const ARMED: Color = Color::srgba(0.62, 0.16, 0.12, 0.96);
/// A button with nothing to act on yet.
const DISABLED: Color = Color::srgba(0.04, 0.05, 0.05, 0.55);

fn btn(action: AdminAction, accent: Color) -> impl Bundle {
    (
        Button,
        ControlBtn(action),
        Node {
            padding: UiRect::axes(px(12), px(7)),
            border: UiRect::all(px(1.5)),
            ..default()
        },
        BackgroundColor(BUTTON_BACKGROUND),
        BorderColor::all(accent),
        children![label(action.label(), 13., hud_style::MENU_TEXT)],
    )
}

/// A smaller button for one choice among several.
fn chip(action: AdminAction, accent: Color) -> impl Bundle {
    // Keep these choices on as few lines as they fit, beside their label.
    let inset = if matches!(
        action,
        AdminAction::Iff(_)
            | AdminAction::TeamKills(_)
            | AdminAction::CustomKills
            | AdminAction::Respawns(_)
            | AdminAction::LessRespawns
            | AdminAction::MoreRespawns
            | AdminAction::SunAuto
            | AdminAction::SunBack
            | AdminAction::SunOn
    ) {
        5
    } else {
        9
    };
    (
        Button,
        ControlBtn(action),
        Node {
            padding: UiRect::axes(px(inset), px(4)),
            border: UiRect::all(px(1.)),
            ..default()
        },
        BackgroundColor(BUTTON_BACKGROUND),
        BorderColor::all(accent),
        children![label(action.label(), 12., hud_style::MENU_TEXT)],
    )
}

/// The time between the clock's arrows. A press opens it for typing.
fn clock_field(accent: Color) -> impl Bundle {
    (
        Button,
        ControlBtn(AdminAction::Clock),
        Node {
            width: px(64),
            justify_content: JustifyContent::Center,
            padding: UiRect::axes(px(9), px(4)),
            border: UiRect::all(px(1.)),
            ..default()
        },
        BackgroundColor(BUTTON_BACKGROUND),
        BorderColor::all(accent),
        children![(ClockText, label("--:--", 12., hud_style::MENU_TEXT))],
    )
}

/// The degrees between the sun's arrows. A press opens them for typing.
fn sun_field(accent: Color) -> impl Bundle {
    (
        Button,
        ControlBtn(AdminAction::SunDegrees),
        Node {
            width: px(44),
            justify_content: JustifyContent::Center,
            padding: UiRect::axes(px(5), px(4)),
            border: UiRect::all(px(1.)),
            ..default()
        },
        BackgroundColor(BUTTON_BACKGROUND),
        BorderColor::all(accent),
        children![(SunText, label("--", 12., hud_style::MENU_TEXT))],
    )
}

/// `Auto`, and the sun's direction between its arrows.
fn sun_controls(row: &mut ChildSpawnerCommands, accent: Color) {
    row.spawn(chip(AdminAction::SunAuto, accent));
    row.spawn(chip(AdminAction::SunBack, accent));
    row.spawn(sun_field(accent));
    row.spawn(chip(AdminAction::SunOn, accent));
}

/// The kinds of respawn rule, and the number between its arrows.
fn respawn_controls(row: &mut ChildSpawnerCommands, accent: Color) {
    for rule in Respawns::ALL {
        row.spawn(chip(AdminAction::Respawns(rule), accent));
    }
    // One piece, so the arrows never part from the number.
    row.spawn(Node {
        column_gap: px(6),
        ..default()
    })
    .with_children(|number| {
        number.spawn(chip(AdminAction::LessRespawns, accent));
        number.spawn(respawns_field(accent));
        number.spawn(chip(AdminAction::MoreRespawns, accent));
    });
}

/// The number between the respawn arrows. A press opens it for typing.
fn respawns_field(accent: Color) -> impl Bundle {
    (
        Button,
        ControlBtn(AdminAction::RespawnCount),
        Node {
            width: px(34),
            justify_content: JustifyContent::Center,
            padding: UiRect::axes(px(5), px(4)),
            border: UiRect::all(px(1.)),
            ..default()
        },
        BackgroundColor(BUTTON_BACKGROUND),
        BorderColor::all(accent),
        children![(RespawnsText, label("--", 12., hud_style::MENU_TEXT))],
    )
}

/// The kill zone's row, which explains itself under the pointer.
#[derive(Component)]
pub(super) struct KillzoneRow;
#[derive(Component)]
pub(super) struct KillzoneTip;

const KILLZONE_TIP: &str = "\
Inside the killzone a frag deals full damage: 100, which kills. \
From its edge the damage falls in a straight line to 0 at the \
Frag Grenade Damage Radius.

Example: Damage Radius 10 m, Killzone Radius 5 m
  0 to 5 m   100 damage (dead)
  6 m         80 damage
  7 m         60 damage
  8 m         40 damage
  9 m         20 damage
  10 m         0 damage

Distance runs from the blast to the torso. Solid cover in between \
stops all damage. A killzone wider than the damage radius ends at \
the damage radius.";

/// Opens beside the row, over the other column, so no grenade value hides
/// behind it. The pointer passes through.
fn killzone_tip_box(row: &mut ChildSpawnerCommands, accent: Color) {
    row.spawn((label("?", 12., accent), bevy::picking::Pickable::IGNORE));
    row.spawn((
        KillzoneTip,
        GlobalZIndex(46),
        bevy::picking::Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            right: percent(100.),
            top: px(-60),
            width: px(420),
            margin: UiRect::right(px(12)),
            padding: UiRect::all(px(12)),
            display: Display::None,
            ..default()
        },
        BackgroundColor(hud_style::MENU_PANEL.with_alpha(1.)),
        hud_style::panel_outline(accent),
        children![(
            label(KILLZONE_TIP, 12., hud_style::MENU_TEXT),
            bevy::picking::Pickable::IGNORE,
        )],
    ));
}

/// Explains the kill zone while the pointer is on its row.
pub(super) fn killzone_tip(
    row: Single<&hud_style::Hovered, With<KillzoneRow>>,
    mut tip: Single<&mut Node, With<KillzoneTip>>,
) {
    let display = if row.get() {
        Display::Flex
    } else {
        Display::None
    };
    if tip.display != display {
        tip.display = display;
    }
}

/// A tuned value between its arrows. A press on the value opens it for typing.
fn knob_row(parent: &mut ChildSpawnerCommands, knob: Knob, muted: Color, accent: Color) {
    let mut line = parent.spawn(row());
    if knob == Knob::FragKillzone {
        line.insert((KillzoneRow, hud_style::Hovered::default()));
    }
    line.with_children(|row| {
        row.spawn((
            label(knob.label(), 12., muted),
            Node {
                width: px(214),
                ..default()
            },
        ));
        row.spawn(chip(AdminAction::Less(knob), accent));
        row.spawn((
            Button,
            ControlBtn(AdminAction::Type(knob)),
            Node {
                width: px(92),
                justify_content: JustifyContent::Center,
                padding: UiRect::axes(px(6), px(4)),
                border: UiRect::all(px(1.)),
                ..default()
            },
            BackgroundColor(BUTTON_BACKGROUND),
            BorderColor::all(accent),
            children![(KnobText(knob), label("", 12., hud_style::MENU_TEXT))],
        ));
        row.spawn(chip(AdminAction::More(knob), accent));
        if knob == Knob::FragKillzone {
            killzone_tip_box(row, hud_style::MENU_TITLE);
        }
    });
}

/// An option with a box to tick.
fn check(action: AdminAction, accent: Color) -> impl Bundle {
    // The minimap's three boxes share one line beside their label.
    let (inset, size) = if matches!(action, AdminAction::Sense(_)) {
        (UiRect::axes(px(5), px(4)), 11.)
    } else {
        (UiRect::axes(px(10), px(6)), 13.)
    };
    (
        Button,
        ControlBtn(action),
        Node {
            padding: inset,
            border: UiRect::all(px(1.)),
            flex_shrink: 0.,
            ..default()
        },
        BackgroundColor(BUTTON_BACKGROUND),
        BorderColor::all(accent),
        children![(CheckText(action), label("", size, hud_style::MENU_TEXT))],
    )
}

/// A section title with a rule under it.
pub(super) fn heading(text: &str, color: Color) -> impl Bundle {
    (
        label(text, 12., color),
        Node {
            margin: UiRect::top(px(4)),
            padding: UiRect::bottom(px(3)),
            border: UiRect::bottom(px(1)),
            ..default()
        },
        BorderColor::all(hud_style::BORDER_NORMAL),
    )
}

/// A labelled row of choices that wraps rather than overflow its column.
pub(super) fn setting(
    parent: &mut ChildSpawnerCommands,
    name: &str,
    muted: Color,
    choices: impl FnOnce(&mut ChildSpawnerCommands),
) {
    parent
        .spawn(Node {
            column_gap: px(6),
            row_gap: px(6),
            align_items: AlignItems::Center,
            flex_wrap: FlexWrap::Wrap,
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                label(name, 11., muted),
                Node {
                    width: px(120),
                    ..default()
                },
            ));
            choices(row);
        });
}

/// One of the admin view's two columns.
pub(super) fn column() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(7),
        flex_grow: 1.,
        flex_basis: px(0),
        min_width: px(0),
        ..default()
    }
}

pub(super) fn row() -> Node {
    Node {
        column_gap: px(8),
        align_items: AlignItems::Center,
        ..default()
    }
}

fn field(kind: Field) -> impl Bundle {
    (
        Node {
            min_width: px(220),
            padding: UiRect::axes(px(8), px(6)),
            border: UiRect::all(px(1.)),
            ..default()
        },
        BackgroundColor(Color::srgba(0., 0., 0., 0.5)),
        BorderColor::all(hud_style::BORDER_NORMAL),
        children![(FieldText(kind), label("_", 14., hud_style::MENU_TEXT))],
    )
}

pub(super) fn setup(mut commands: Commands) {
    let amber = hud_style::MENU_TITLE;
    let warn = Color::srgb(0.95, 0.45, 0.35);
    let calm = hud_style::BORDER_NORMAL;
    let muted = scene::color(hud_style::TEXT_SECONDARY);
    let go = Color::srgb(0.55, 0.85, 0.55);

    commands
        .spawn((
            Root,
            GlobalZIndex(45),
            Node {
                position_type: PositionType::Absolute,
                top: px(12),
                left: percent(50.),
                margin: UiRect::left(px(-450)),
                width: px(900),
                padding: UiRect::all(px(12)),
                flex_direction: FlexDirection::Column,
                row_gap: px(8),
                display: Display::None,
                ..default()
            },
            BackgroundColor(hud_style::MENU_PANEL),
            hud_style::panel_outline(hud_style::BORDER_NORMAL),
        ))
        .with_children(|root| {
            // Close sits with the title, so every view has it in one place.
            root.spawn(Node {
                justify_content: JustifyContent::SpaceBetween,
                ..row()
            })
            .with_children(|row| {
                row.spawn((Title, label("SERVER CONTROLS (ADMIN)", 16., amber)));
                row.spawn(chip(AdminAction::Close, calm));
            });
            root.spawn((TabBar, row())).with_children(|row| {
                for tab in [Tab::Match, Tab::World, Tab::Diagnostics] {
                    row.spawn(btn(AdminAction::Tab(tab), amber));
                }
            });
            root.spawn((
                LoginView,
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(8),
                    ..default()
                },
            ))
            .with_children(|login| {
                login.spawn(label(
                    "Enter the server's admin password.",
                    13.,
                    hud_style::MENU_TEXT,
                ));
                login.spawn(row()).with_children(|row| {
                    row.spawn(field(Field::Login));
                    row.spawn(btn(AdminAction::Login, amber));
                });
                login.spawn((LoginHint, label("", 12., muted)));
            });
            root.spawn((
                AdminView,
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(8),
                    ..default()
                },
            ))
            .with_children(|admin| {
                // Header: what runs, then who is on and how it is set up.
                admin
                    .spawn((
                        Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: px(3),
                            padding: UiRect::axes(px(10), px(7)),
                            border: UiRect::left(px(2)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0., 0., 0., 0.35)),
                        BorderColor::all(amber),
                    ))
                    .with_children(|header| {
                        header.spawn((StatusText, label("", 14., hud_style::MENU_TEXT)));
                        header.spawn((StatusDetail, label("", 12., muted)));
                    });
                admin
                    .spawn((
                        Page(Tab::Match),
                        Node {
                            column_gap: px(24),
                            align_items: AlignItems::FlexStart,
                            ..default()
                        },
                    ))
                    .with_children(|columns| {
                        // Wide enough for the respawn controls on one line,
                        // and close enough for Team Deathmatch to fit 720 px.
                        let wide = Node {
                            flex_grow: 1.4,
                            row_gap: px(5),
                            ..column()
                        };
                        columns.spawn(wide).with_children(|left| {
                            left.spawn(heading("MATCH", amber));
                            left.spawn((RoundControl, row())).with_children(|row| {
                                row.spawn(btn(AdminAction::MatchStart, go));
                            });
                            left.spawn((
                                NoRoundsNote,
                                Node {
                                    display: Display::None,
                                    max_width: px(400),
                                    ..default()
                                },
                            ))
                            .with_children(|note| {
                                note.spawn(label(net::NO_ROUNDS, 11., muted));
                            });
                            setting(left, "IFF", muted, |row| {
                                for mode in net::Iff::ALL {
                                    row.spawn(chip(AdminAction::Iff(mode), calm));
                                }
                            });
                            setting(left, "ENEMY MINIMAP APPEARANCE", muted, |row| {
                                for sense in Sense::ALL {
                                    row.spawn(check(AdminAction::Sense(sense), calm));
                                }
                            });
                            setting(left, "", muted, |row| {
                                row.spawn(chip(AdminAction::Senses(true), calm));
                                row.spawn(chip(AdminAction::Senses(false), calm));
                            });
                            setting(left, "FREEZE TIME", muted, |row| {
                                for seconds in FREEZE_CHOICES {
                                    row.spawn(chip(AdminAction::Freeze(seconds), calm));
                                }
                            });
                            setting(left, "RESPAWNS", muted, |row| {
                                respawn_controls(row, calm);
                            });
                            for (mode, choices, action) in [
                                (
                                    net::GameMode::Deathmatch,
                                    TIME_LIMIT_CHOICES.as_slice(),
                                    AdminAction::TimeLimit as fn(u8) -> AdminAction,
                                ),
                                (
                                    net::GameMode::Team,
                                    TEAM_TIME_CHOICES.as_slice(),
                                    AdminAction::TeamTime,
                                ),
                            ] {
                                left.spawn((
                                    LimitsView(mode),
                                    Node {
                                        display: Display::None,
                                        flex_direction: FlexDirection::Column,
                                        row_gap: px(8),
                                        ..default()
                                    },
                                ))
                                .with_children(|panel| {
                                    setting(panel, "TIME LIMIT", muted, |row| {
                                        for &minutes in choices {
                                            row.spawn(chip(action(minutes), calm));
                                        }
                                    });
                                    if mode == net::GameMode::Team {
                                        setting(panel, "WINNING SCORE", muted, |row| {
                                            for kills in TEAM_KILL_CHOICES {
                                                row.spawn(chip(
                                                    AdminAction::TeamKills(kills),
                                                    calm,
                                                ));
                                            }
                                            row.spawn(chip(AdminAction::CustomKills, calm));
                                            row.spawn(field(Field::WinningScore));
                                        });
                                    }
                                });
                            }
                            left.spawn(heading("BOTS", amber));
                            left.spawn(row()).with_children(|row| {
                                row.spawn(btn(AdminAction::AddBot, amber));
                                row.spawn(btn(AdminAction::RemoveBot, calm));
                                row.spawn(btn(AdminAction::RemoveAllBots, calm));
                            });
                            setting(left, "BOT SKILL", muted, |row| {
                                for skill in 1..=5 {
                                    row.spawn(chip(AdminAction::Skill(skill), calm));
                                }
                            });
                            left.spawn((SkillText, label("", 11., muted)));
                            left.spawn((
                                RoundControl,
                                heading("DISRUPTIVE  -  CLICK TWICE TO CONFIRM", warn),
                            ));
                            left.spawn((RoundControl, row())).with_children(|row| {
                                row.spawn(btn(AdminAction::MatchRestart, warn));
                                row.spawn(btn(AdminAction::MatchEnd, warn));
                            });
                            left.spawn(heading("ACCOUNT", amber));
                            left.spawn(Node {
                                flex_wrap: FlexWrap::Wrap,
                                row_gap: px(6),
                                ..row()
                            })
                            .with_children(|row| {
                                row.spawn(btn(AdminAction::Password, calm));
                                row.spawn(field(Field::NewPassword));
                                row.spawn(btn(AdminAction::Logout, calm));
                            });
                        });
                        columns.spawn(column()).with_children(|right| {
                            // Players (#109): each Kick sits in line with its name.
                            right.spawn((PlayersLabel, heading("PLAYERS", amber)));
                            // Rows sit close, so a full server still fits 720 px.
                            let mut players = right.spawn(Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: px(3),
                                ..default()
                            });
                            players.with_children(|right| {
                                for i in 0..ROWS {
                                    right
                                        .spawn((
                                            PlayerRow(i),
                                            Node {
                                                display: Display::None,
                                                justify_content: JustifyContent::SpaceBetween,
                                                ..row()
                                            },
                                        ))
                                        .with_children(|row| {
                                            row.spawn((
                                                PlayerName(i),
                                                label("", 13., hud_style::MENU_TEXT),
                                                Node {
                                                    flex_grow: 1.,
                                                    overflow: Overflow::clip_x(),
                                                    ..default()
                                                },
                                            ));
                                            row.spawn(chip(AdminAction::Kick(i), warn));
                                        });
                                }
                            });
                        });
                    });
                admin
                    .spawn((
                        Page(Tab::World),
                        Node {
                            column_gap: px(16),
                            align_items: AlignItems::FlexStart,
                            ..default()
                        },
                    ))
                    .with_children(|columns| {
                        // Map and mode wait for one Apply: they share a restart.
                        columns
                            .spawn(Node {
                                flex_grow: 2.,
                                ..column()
                            })
                            .with_children(|pair| {
                                pair.spawn(Node {
                                    column_gap: px(16),
                                    ..default()
                                })
                                .with_children(|lists| {
                                    lists.spawn(column()).with_children(|side| {
                                        side.spawn(heading("MODE", amber));
                                        pick_list::list(side, (), |list| {
                                            for (slug, name) in MODES {
                                                let act = AdminAction::PickMode(slug);
                                                list.spawn((
                                                    ControlBtn(act),
                                                    pick_list::item(name),
                                                ));
                                            }
                                        });
                                    });
                                    lists.spawn(column()).with_children(|side| {
                                        side.spawn(heading("MAP", amber));
                                        pick_list::list(side, MapList, |_| {});
                                    });
                                });
                                pair.spawn(row()).with_children(|row| {
                                    row.spawn(btn(AdminAction::Switch, warn));
                                    row.spawn(btn(AdminAction::EditMap, calm));
                                });
                            });
                        columns.spawn(column()).with_children(|side| {
                            side.spawn(heading("TIME OF DAY", amber));
                            pick_list::list(side, (), |list| {
                                for time in TimeOfDay::ALL {
                                    let act = AdminAction::TimeOfDay(time);
                                    list.spawn((ControlBtn(act), pick_list::item(act.label())));
                                }
                            });
                            side.spawn(row()).with_children(|row| {
                                row.spawn(label("CLOCK", 11., muted));
                                row.spawn(chip(AdminAction::Earlier, calm));
                                row.spawn(clock_field(calm));
                                row.spawn(chip(AdminAction::Later, calm));
                            });
                            side.spawn(label("SUN DIRECTION (DEGREES)", 11., muted));
                            side.spawn(row()).with_children(|row| {
                                sun_controls(row, calm);
                            });
                        });
                        columns.spawn(column()).with_children(|side| {
                            side.spawn(heading("WEATHER", amber));
                            pick_list::list(side, (), |list| {
                                for weather in Weather::ALL {
                                    let act = AdminAction::Weather(weather);
                                    list.spawn((ControlBtn(act), pick_list::item(act.label())));
                                }
                            });
                        });
                    });
            });
            // Testing the game sits on its own page, apart from the match.
            root.spawn((
                ToolsView,
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(8),
                    ..default()
                },
            ))
            .with_children(|tools| {
                tools
                    .spawn(Node {
                        column_gap: px(24),
                        align_items: AlignItems::FlexStart,
                        ..default()
                    })
                    .with_children(|columns| {
                        columns.spawn(column()).with_children(|left| {
                            left.spawn(heading("MOVEMENT", amber));
                            for knob in &Knob::ALL[..7] {
                                knob_row(left, *knob, muted, calm);
                            }
                        });
                        columns.spawn(column()).with_children(|right| {
                            right.spawn(heading("GRENADES", amber));
                            for knob in &Knob::ALL[7..] {
                                knob_row(right, *knob, muted, calm);
                            }
                            right.spawn(row()).with_children(|row| {
                                row.spawn(btn(AdminAction::ResetTuning, warn));
                            });
                            right.spawn(heading("TESTING", amber));
                            right
                                .spawn(Node {
                                    flex_wrap: FlexWrap::Wrap,
                                    row_gap: px(6),
                                    ..row()
                                })
                                .with_children(|row| {
                                    for action in CHECKS {
                                        row.spawn(check(action, calm));
                                    }
                                });
                        });
                    });
                let offline = Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(7),
                    ..default()
                };
                tools.spawn((OfflineView, offline)).with_children(|part| {
                    part.spawn(heading("RESPAWNS & SUN", amber));
                    setting(part, "RESPAWNS", muted, |row| respawn_controls(row, calm));
                    setting(part, "SUN DIRECTION (DEGREES)", muted, |row| {
                        sun_controls(row, calm);
                    });
                });
                tools.spawn(heading("TOOLS", amber));
                tools.spawn(row()).with_children(|row| {
                    for action in TOOLS.into_iter().filter(|a| !CHECKS.contains(a)) {
                        let accent = if action == AdminAction::ResetRange {
                            warn
                        } else {
                            calm
                        };
                        row.spawn(btn(action, accent));
                    }
                });
            });
            root.spawn((
                FeedbackText,
                label(
                    "Permissions are enforced on the server. F5 or Esc to close.",
                    12.,
                    amber,
                ),
            ));
        });
}

/// Type into the active field. Returns true when Enter submits it.
fn type_into(
    typed: &mut String,
    field: Field,
    keyboard: &mut MessageReader<KeyboardInput>,
) -> bool {
    let mut enter = false;
    for event in keyboard.read().filter(|e| e.state.is_pressed()) {
        match &event.logical_key {
            Key::Enter => enter = true,
            Key::Backspace => {
                typed.pop();
            }
            _ => {
                if let Some(text) = &event.text {
                    typed.extend(
                        text.chars()
                            .filter(|c| field.takes(*c))
                            .take(field.limit().saturating_sub(typed.len())),
                    );
                }
            }
        }
    }
    enter
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update(
    mut commands: Commands,
    mut state: ResMut<ServerControls>,
    mut link: Option<ResMut<net::Client>>,
    mut map: ResMut<Range>,
    mut player: ResMut<Player>,
    prefs: Res<settings::Settings>,
    browser: Res<browser::Browser>,
    mut controls: ResMut<Controls>,
    keys: Res<ButtonInput<KeyCode>>,
    mut keyboard: MessageReader<KeyboardInput>,
    mut nodes: ParamSet<(
        Single<&mut Node, With<Root>>,
        Single<&mut Node, With<LoginView>>,
        Single<&mut Node, With<AdminView>>,
        Query<(&Page, &mut Node)>,
        Single<Entity, With<MapList>>,
        Query<(&PlayerRow, &mut Node)>,
        Query<&mut Node>,
        Query<(&LimitsView, &mut Node)>,
    )>,
    mut texts: ParamSet<(
        Query<(&mut Text, Has<StatusDetail>), Or<(With<StatusText>, With<StatusDetail>)>>,
        Single<&mut Text, With<FeedbackText>>,
        Query<(&FieldText, &mut Text, &ChildOf)>,
        Query<(&PlayerName, &mut Text)>,
        Single<&mut Text, With<PlayersLabel>>,
        Single<&mut Text, With<SkillText>>,
        Single<&mut Text, With<LoginHint>>,
    )>,
    interactions: Query<&ControlBtn, Added<hud_style::Pressed>>,
    mut buttons: Query<(&ControlBtn, &mut BackgroundColor)>,
    mut range: ResMut<Offline>,
) {
    let online = link
        .as_deref()
        .is_some_and(|l| l.error.is_none() && !l.retrying() && l.id != 0);
    let offline = link.is_none();
    let admin = online && link.as_deref().is_some_and(net::Client::admin);
    revoke(offline, admin, &mut player, &mut controls);
    let can_inspect = link.as_deref().is_some_and(net::Client::can_inspect);
    controls.debug &= can_inspect;
    let occluded = prefs.open
        || browser.open
        || controls.feedback
        || controls.draft.is_some()
        || controls.console.is_some();

    match link.as_deref().filter(|_| online) {
        Some(l) => state.observe(
            l.admin(),
            l.lobby_account(),
            l.printed(),
            l.console().back().map(String::as_str),
        ),
        None => {
            state.granted = None;
            state.password_sent = false;
        }
    }
    let was_open = state.open;
    if !(online || offline) || occluded {
        state.open = false;
    } else if keys.just_pressed(KeyCode::F5) {
        state.open = !state.open;
    } else if state.open && keys.just_pressed(KeyCode::Escape) {
        state.open = false;
    }
    if state.open != was_open {
        state.pending_confirm = None;
        state.stop_typing();
    }

    nodes.p0().display = if state.open {
        Display::Flex
    } else {
        Display::None
    };
    if !state.open {
        keyboard.clear();
        return;
    }

    // The transport represents free-for-all with no team match. A pending
    // mode selection must not retarget a click before the server switches.
    let mode = link
        .as_deref()
        .and_then(net::Client::game)
        .map_or(net::GameMode::Deathmatch, |g| g.mode);
    show_limits(mode, &mut nodes.p7());
    if mode != net::GameMode::Team && state.scoring {
        state.scoring = false;
        state.typed.clear();
    }
    let (maps, current_slug) = link
        .as_deref()
        .and_then(net::Client::maps)
        .unwrap_or((&[], crate::sim::maps::id(map.3)));
    let changed = state.sync_maps(maps, current_slug);
    let mut orders = vec![];
    let field = state.field(admin || offline);
    match field {
        Some(field) if type_into(&mut state.typed, field, &mut keyboard) => {
            orders.extend(state.submit(field));
        }
        _ => keyboard.clear(),
    }
    for ControlBtn(action) in &interactions {
        // A click on a row rendered before an insertion must not pick its new occupant.
        if changed && matches!(action, AdminAction::Pick(_)) {
            continue;
        }
        // A pressed button may belong to the previous frame's panel.
        match action {
            AdminAction::TimeLimit(_) if mode != net::GameMode::Deathmatch => continue,
            AdminAction::TeamTime(_) | AdminAction::TeamKills(_) | AdminAction::CustomKills
                if mode != net::GameMode::Team =>
            {
                continue;
            }
            _ => {}
        }
        if let Some(said) = use_tool(
            *action,
            offline,
            admin,
            can_inspect,
            &mut map,
            &mut player,
            &mut controls,
        ) {
            state.pending_confirm = None;
            state.feedback = said;
            if *action == AdminAction::ResetRange {
                range.restart();
                state.open = false;
            }
        } else {
            orders.extend(state.trigger(*action));
        }
    }
    if !state.feedback.is_empty() {
        texts.p1().0 = state.feedback.clone();
    }
    nodes.p1().display = if admin || offline {
        Display::None
    } else {
        Display::Flex
    };
    nodes.p2().display = if admin && state.tab != Tab::Diagnostics {
        Display::Flex
    } else {
        Display::None
    };
    for (page, mut node) in &mut nodes.p3() {
        node.display = if page.0 == state.tab {
            Display::Flex
        } else {
            Display::None
        };
    }
    let Some(link) = link.as_deref_mut() else {
        nodes.p0().display = if state.open {
            Display::Flex
        } else {
            Display::None
        };
        return;
    };
    for order in orders {
        if order.starts_with("/login ") {
            state.waiting = Some(link.printed());
            state.password_sent = true;
        }
        link.say(order);
        state.last_order = Some(Instant::now());
    }

    state.roster = link
        .scores()
        .iter()
        .filter(|s| !s.bot && s.id != link.id)
        .take(ROWS)
        .map(|s| (s.id, s.name.clone()))
        .collect();
    let current_mode_slug = mode.slug();
    if state.mode_choice == Some(current_mode_slug) {
        state.mode_choice = None;
        state.describe_running(mode.label());
    }
    if changed {
        let entity = *nodes.p4();
        commands
            .entity(entity)
            .despawn_related::<Children>()
            .with_children(|list| {
                for (index, slug) in state.maps.iter().enumerate() {
                    let name = super::match_lobby::map_label(slug);
                    list.spawn((ControlBtn(AdminAction::Pick(index)), pick_list::item(&name)));
                }
            });
    }
    let current_slug = link
        .maps()
        .map_or(crate::sim::maps::id(map.3), |(_, current)| current);

    for (row, mut node) in &mut nodes.p5() {
        node.display = if row.0 < state.roster.len() {
            Display::Flex
        } else {
            Display::None
        };
    }

    let [running, setup] = header(&map.title(), link.game(), link.scores(), link.iff());
    for (mut text, detail) in &mut texts.p0() {
        text.0 = if detail {
            setup.clone()
        } else {
            running.clone()
        };
    }
    let picked_mode = state.mode_choice.unwrap_or(current_mode_slug);
    let picked_map = state.choice.as_deref().unwrap_or(current_slug);
    let active = state.field(admin);
    let masked = format!("{}_", "*".repeat(state.typed.len()));
    let mut boxes = vec![];
    for (FieldText(kind), mut text, parent) in &mut texts.p2() {
        text.0 = match active {
            // A score is not secret: it shows as typed.
            Some(Field::WinningScore) if *kind == Field::WinningScore => {
                format!("{}_", state.typed)
            }
            Some(field) if field == *kind => masked.clone(),
            _ => String::new(),
        };
        match kind {
            Field::NewPassword => boxes.push((parent.parent(), state.changing)),
            Field::WinningScore => boxes.push((parent.parent(), state.scoring)),
            Field::Login | Field::Respawns | Field::Sun | Field::Time | Field::Knob(_) => {}
        }
    }
    for (entity, shown) in boxes {
        if let Ok(mut node) = nodes.p6().get_mut(entity) {
            node.display = if shown { Display::Flex } else { Display::None };
        }
    }
    let skill = state.bot_skill();
    texts.p5().0 = format!("next bot: {skill}  (1 easiest, 5 hardest)");
    texts.p6().0 = login_hint(link.lobby_account()).into();
    let game = link.game();
    for (ControlBtn(action), mut colour) in &mut buttons {
        let shade = if state.pending_confirm == Some(*action) {
            ARMED
        } else if *action == AdminAction::Tab(state.tab)
            || selected(
                *action,
                game.as_ref(),
                link.iff(),
                state.shown_minimap(),
                skill,
                link.environment(),
            )
            || match *action {
                AdminAction::PickMode(slug) => slug == picked_mode,
                AdminAction::Pick(i) => state.maps.get(i).is_some_and(|m| m == picked_map),
                _ => false,
            }
        {
            LIT
        } else if *action == AdminAction::Switch
            && state.mode_choice.is_none()
            && state.choice.is_none()
        {
            DISABLED
        } else if TOOLS.contains(action) || state.kept_lit(*action).is_some() {
            continue; // lit by `tools_view` and `respawns_view`
        } else {
            BUTTON_BACKGROUND
        };
        if colour.0 != shade {
            colour.0 = shade;
        }
    }
    texts.p4().0 = if state.roster.is_empty() {
        "PLAYERS: nobody else is connected".into()
    } else {
        "PLAYERS".into()
    };
    for (PlayerName(i), mut text) in &mut texts.p3() {
        if let Some((id, name)) = state.roster.get(*i) {
            text.0 = roster_name(name, *id);
        }
    }
}

/// Sends the time and sun direction the admin stepped or typed and the
/// minimap boxes ticked, also just after the menu closes, and shows the time
/// on the clock and the direction below it.
pub(super) fn clock(
    mut link: Option<ResMut<net::Client>>,
    mut state: ResMut<ServerControls>,
    map: Res<Range>,
    mut text: Single<&mut Text, With<ClockText>>,
    mut degrees: Query<&mut Text, (With<SunText>, Without<ClockText>)>,
) {
    if state.open {
        let env = link
            .as_deref()
            .map_or_else(default, net::Client::environment);
        let sky = Atmosphere::new(map.5.environment.as_ref(), Environment { sun: None, ..env });
        state.auto_sun = weather::bearing(sky.sun_direction);
        let shown = state.sun_text();
        for mut text in &mut degrees {
            if text.0 != shown {
                text.0.clone_from(&shown);
            }
        }
    }
    let admin = |l: &&mut ResMut<net::Client>| l.error.is_none() && !l.retrying() && l.admin();
    // Offline `respawns_view` turns the sun.
    if link.is_some() && link.as_mut().filter(admin).is_none() {
        state.pending_sun = None;
    }
    let Some(link) = link.as_mut().filter(admin) else {
        state.pending_time = None;
        state.pending_minimap = None;
        return;
    };
    let now = Instant::now();
    if let Some(order) = state.due_time(link.environment().time, now) {
        link.say(order);
    }
    if let Some(order) = state.due_sun(link.environment().sun, now) {
        link.say(order);
    }
    if let Some(order) = state.due_minimap(link.enemy_map(), now) {
        link.say(order);
    }
    let shown = state.clock_text();
    if text.0 != shown {
        text.0 = shown;
    }
}

/// Sends the respawn rule the admin picked, stepped or typed, also just after
/// the menu closes, and shows it. Offline it and the sun's direction apply at
/// once. Controls without a use are greyed out.
pub(super) fn respawns_view(
    mut link: Option<ResMut<net::Client>>,
    mut state: ResMut<ServerControls>,
    mut offline: ResMut<Offline>,
    mut numbers: Query<&mut Text, With<RespawnsText>>,
    mut buttons: Query<(&ControlBtn, &Children, &mut BackgroundColor)>,
    mut colours: Query<&mut TextColor>,
) {
    match link.as_mut() {
        None => state.settle_offline(&mut offline),
        Some(link) if link.error.is_none() && !link.retrying() && link.admin() => {
            let mode = link.game().map_or(net::GameMode::Deathmatch, |g| g.mode);
            if let Some(order) = state.due_respawns(link.respawns(), mode, Instant::now()) {
                link.say(order);
            }
        }
        Some(_) => {
            state.pending_respawns = None;
            return;
        }
    }
    if !state.open {
        return;
    }
    let shown = state.respawns_text();
    for mut number in &mut numbers {
        if number.0 != shown {
            number.0.clone_from(&shown);
        }
    }
    for (ControlBtn(action), children, mut fill) in &mut buttons {
        let Some(lit) = state.kept_lit(*action) else {
            continue;
        };
        let (colour, shade) = if state.respawns_off(*action) {
            let muted = scene::color(hud_style::TEXT_MUTED).with_alpha(0.55);
            (muted, DISABLED)
        } else {
            let shade = if lit { LIT } else { BUTTON_BACKGROUND };
            (hud_style::MENU_TEXT, shade)
        };
        fill.set_if_neq(BackgroundColor(shade));
        for child in children {
            if let Ok(mut text) = colours.get_mut(*child) {
                text.set_if_neq(TextColor(colour));
            }
        }
    }
}

/// Sends the values and test orders of the Diagnostics page, or applies them
/// at once offline, and shows what is in force.
pub(super) fn diagnostics(
    mut link: Option<ResMut<net::Client>>,
    mut state: ResMut<ServerControls>,
    mut player: ResMut<Player>,
    controls: Res<Controls>,
    mut knobs: Query<(&KnobText, &mut Text)>,
    mut checks: Query<(&CheckText, &mut Text), Without<KnobText>>,
) {
    match link.as_mut() {
        None => state.test_offline(&mut player),
        Some(link) if link.error.is_none() && !link.retrying() && link.admin() => {
            let (tuning, endless) = (link.tuning(), link.endless());
            if let Some(order) = state.due_test(tuning, endless, Instant::now()) {
                link.say(order);
            }
        }
        Some(_) => {
            state.pending_tuning = None;
            state.tests.clear();
        }
    }
    if !state.open {
        return;
    }
    for (KnobText(knob), mut text) in &mut knobs {
        let shown = state.knob_text(*knob);
        if text.0 != shown {
            text.0 = shown;
        }
    }
    for (CheckText(action), mut text) in &mut checks {
        let on = match action {
            AdminAction::RedImpacts => controls.red_impacts,
            AdminAction::Endless => state.live_endless,
            AdminAction::Sense(sense) => state.shown_minimap().has(*sense),
            // Ticked at full health; a wound clears it, a click heals again.
            _ => player.health.hp > 0 && !player.health.needs_treatment(),
        };
        let shown = format!("[{}] {}", if on { "x" } else { " " }, action.label());
        if text.0 != shown {
            text.0 = shown;
        }
    }
}

/// Offers the pages to a signed-in admin. Offline there is no match to run,
/// so the tools are the only page.
pub(super) fn tab_bar(link: Option<Res<net::Client>>, mut bar: Single<&mut Node, With<TabBar>>) {
    bar.display = if link.is_some_and(|l| l.admin()) {
        Display::Flex
    } else {
        Display::None
    };
}

/// Shows the range tools this session may use, lit while on (#288).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn tools_view(
    link: Option<Res<net::Client>>,
    state: Res<ServerControls>,
    controls: Res<Controls>,
    player: Res<Player>,
    mut view: Single<&mut Node, With<ToolsView>>,
    mut extra: Single<&mut Node, (With<OfflineView>, Without<ToolsView>, Without<ControlBtn>)>,
    mut title: Single<&mut Text, With<Title>>,
    mut buttons: Query<(&ControlBtn, &mut Node, &mut BackgroundColor), Without<ToolsView>>,
) {
    if !state.open {
        return;
    }
    let offline = link.is_none();
    let allowed = tools(offline, link.as_deref().is_some_and(net::Client::admin));
    view.display = if offline || !allowed.is_empty() && state.tab == Tab::Diagnostics {
        Display::Flex
    } else {
        Display::None
    };
    extra.display = if offline {
        Display::Flex
    } else {
        Display::None
    };
    let heading = if offline {
        "RANGE TOOLS (OFFLINE)"
    } else {
        "SERVER CONTROLS (ADMIN)"
    };
    if title.0 != heading {
        title.0 = heading.into();
    }
    for (ControlBtn(action), mut node, mut colour) in &mut buttons {
        let lit = match action {
            AdminAction::Reveal => controls.reveal,
            AdminAction::Inspect => controls.debug,
            AdminAction::Diagnostics => controls.diagnostics,
            AdminAction::RedImpacts => controls.red_impacts,
            AdminAction::Calibration => player.calibration,
            AdminAction::Noclip => controls.noclip,
            AdminAction::ResetRange => false,
            _ => continue,
        };
        node.display = if allowed.contains(action) {
            Display::Flex
        } else {
            Display::None
        };
        colour.0 = if lit { LIT } else { BUTTON_BACKGROUND };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_list_follows_updates_and_confirms_by_slug() {
        let mut ctrl = ServerControls::default();
        let mut maps = ["castle", "docks", "embassy", "range", "river"]
            .map(String::from)
            .to_vec();
        assert!(ctrl.sync_maps(&maps, "range"));
        maps.insert(0, "alley".into());
        assert!(ctrl.sync_maps(&maps, "range"));
        ctrl.trigger(AdminAction::Pick(0));
        assert_eq!(ctrl.trigger(AdminAction::Switch), None);
        maps.insert(0, "abbey".into());
        ctrl.sync_maps(&maps, "range");
        assert_eq!(
            ctrl.trigger(AdminAction::Switch).as_deref(),
            Some("/map alley")
        );
        ctrl.trigger(AdminAction::Switch);
        maps.remove(1);
        ctrl.sync_maps(&maps, "range");
        assert_eq!(ctrl.choice, None);
        assert_eq!(ctrl.pending_confirm, None);
        // Picking the map that runs leaves nothing to apply, and says so.
        ctrl.choice = Some("range".into());
        ctrl.sync_maps(&maps, "range");
        assert_eq!(ctrl.choice, None);
        assert!(ctrl.feedback.ends_with("is running."), "{}", ctrl.feedback);
    }

    #[test]
    fn respawns_start_at_four_and_grey_out_without_a_number() {
        use AdminAction::{LessRespawns, MoreRespawns, RespawnCount};
        use net::GameMode;
        let mut ctrl = ServerControls::default();
        let mut now = Instant::now();
        let mut live = Respawns::Unlimited;
        let steppers = [LessRespawns, MoreRespawns, RespawnCount];
        // The server takes what is due, one command at a time.
        let mut settle = |ctrl: &mut ServerControls, mode| {
            for _ in 0..4 {
                now += ORDER_GAP;
                if let Some(order) = ctrl.due_respawns(live, mode, now) {
                    live = Respawns::parse(order.split_whitespace().skip(1)).unwrap();
                }
            }
            live
        };
        settle(&mut ctrl, GameMode::Team);
        assert_eq!(ctrl.respawns_text(), "--");
        for (kind, text) in [
            (Respawns::None, "0"),
            (Respawns::Individual(4), "4"),
            (Respawns::None, "0"),
            (Respawns::Team(4), "4"),
        ] {
            ctrl.trigger(AdminAction::Respawns(kind));
            assert_eq!(ctrl.respawns_text(), text);
            assert_eq!(settle(&mut ctrl, GameMode::Team), kind);
            for action in steppers {
                assert_eq!(ctrl.respawns_off(action), text == "0");
            }
        }
        // Quick presses go out as one number, and the kind in force keeps it.
        for _ in 0..3 {
            ctrl.trigger(MoreRespawns);
        }
        ctrl.trigger(LessRespawns);
        assert_eq!(ctrl.respawns_text(), "6");
        assert_eq!(settle(&mut ctrl, GameMode::Team), Respawns::Team(6));
        ctrl.trigger(AdminAction::Respawns(Respawns::Team(4)));
        assert_eq!(ctrl.respawns_text(), "6");
        // Typing.
        ctrl.trigger(RespawnCount);
        assert_eq!(ctrl.field(true), Some(Field::Respawns));
        ctrl.typed = "0".into();
        ctrl.submit(Field::Respawns);
        assert!(ctrl.counting, "0 is None's");
        ctrl.typed = "12".into();
        ctrl.submit(Field::Respawns);
        assert_eq!(settle(&mut ctrl, GameMode::Team), Respawns::Team(12));
        // None blocks every change.
        ctrl.trigger(AdminAction::Respawns(Respawns::None));
        for action in steppers {
            ctrl.trigger(action);
        }
        assert!(!ctrl.counting);
        assert_eq!(ctrl.respawns_text(), "0");
        assert_eq!(settle(&mut ctrl, GameMode::Team), Respawns::None);
        // A deathmatch has no teams, an Elimination round always a limit.
        settle(&mut ctrl, GameMode::Deathmatch);
        assert!(ctrl.respawns_off(AdminAction::Respawns(Respawns::Team(4))));
        settle(&mut ctrl, GameMode::Elimination);
        assert!(ctrl.respawns_off(AdminAction::Respawns(Respawns::Unlimited)));
        ctrl.trigger(AdminAction::Respawns(Respawns::Unlimited));
        assert_eq!(settle(&mut ctrl, GameMode::Elimination), Respawns::None);
    }

    #[test]
    fn server_controls_confirm_disruptive_actions_and_summarize_match_roster() {
        let mut ctrl = ServerControls {
            open: true,
            ..default()
        };
        // Non-disruptive action dispatches immediately.
        assert_eq!(
            ctrl.trigger(AdminAction::AddBot).as_deref(),
            Some("/bots add 3")
        );
        // Switching mode needs a pick from the list, then two clicks.
        ctrl.trigger(AdminAction::PickMode("team"));
        assert_eq!(ctrl.trigger(AdminAction::Switch), None);
        assert_eq!(ctrl.pending_confirm, Some(AdminAction::Switch));
        assert_eq!(
            ctrl.trigger(AdminAction::Switch).as_deref(),
            Some("/mode team")
        );
        assert_eq!(ctrl.pending_confirm, None);

        // With a map picked as well, one restart changes both.
        ctrl.sync_maps(&["castle".into()], "range");
        ctrl.trigger(AdminAction::Pick(0));
        assert_eq!(ctrl.trigger(AdminAction::Switch), None);
        assert_eq!(ctrl.pending_confirm, Some(AdminAction::Switch));
        assert_eq!(
            ctrl.trigger(AdminAction::Switch).as_deref(),
            Some("/map castle team")
        );
        ctrl.mode_choice = None;
        ctrl.trigger(AdminAction::Switch);
        assert_eq!(
            ctrl.trigger(AdminAction::Switch).as_deref(),
            Some("/map castle")
        );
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
        let [running, setup] = header("Embassy", None, &scores, net::Iff::Off);
        assert_eq!(running, "EMBASSY   |   DEATHMATCH   |   LIVE");
        assert_eq!(setup, "1 player   |   1 bot   |   IFF Off");
    }

    #[test]
    fn the_header_names_the_match_and_lights_the_settings_in_force() {
        let game = Match {
            phase: Phase::Live,
            seconds: 252,
            limit: 30,
            mode: net::GameMode::Team,
            freeze: 5,
            ..default()
        };
        let [running, setup] = header("Castle", Some(game), &[], net::Iff::Names);
        assert_eq!(running, "CASTLE   |   TEAM DEATHMATCH   |   LIVE 4:12");
        assert_eq!(
            setup,
            "0 players   |   0 bots   |   IFF Names   |   Freeze 5s"
        );

        use AdminAction::*;
        let lit = |action| {
            selected(
                action,
                Some(&game),
                net::Iff::Names,
                default(),
                2,
                default(),
            )
        };
        assert!(lit(Freeze(5)) && !lit(Freeze(10)));
        assert!(lit(Iff(net::Iff::Names)) && !lit(Iff(net::Iff::Off)));
        assert!(lit(TeamKills(30)) && !lit(TeamKills(50)));
        assert!(lit(Skill(2)) && !lit(Skill(3)));
        assert!(!lit(MatchEnd));
        let deathmatch = Match {
            mode: net::GameMode::Deathmatch,
            ..game
        };
        assert!(
            !selected(
                TeamKills(30),
                Some(&deathmatch),
                net::Iff::Off,
                default(),
                3,
                default()
            ),
            "a deathmatch limit is no team score"
        );
        assert!(!selected(
            Freeze(0),
            None,
            net::Iff::Off,
            default(),
            3,
            default()
        ));
    }

    #[test]
    fn f5_shows_only_the_running_modes_clock_and_score() {
        use bevy::ecs::system::RunSystemOnce;
        use net::GameMode::*;
        let mut app = App::new();
        app.add_systems(Startup, setup);
        app.update();
        let world = app.world_mut();
        for mode in [
            Deathmatch,
            Team,
            Elimination,
            Capture,
            SearchAndDestroy,
            Deathmatch,
        ] {
            world
                .run_system_once(move |mut panels: Query<(&LimitsView, &mut Node)>| {
                    show_limits(mode, &mut panels)
                })
                .unwrap();
            let panels = world
                .query::<(Entity, &LimitsView, &Node)>()
                .iter(world)
                .filter(|(_, _, node)| node.display == Display::Flex)
                .map(|(id, _, _)| id)
                .collect::<Vec<_>>();
            if !matches!(mode, Deathmatch | Team) {
                assert!(panels.is_empty());
                continue;
            }
            assert_eq!(panels.len(), 1);
            let rows = world.get::<Children>(panels[0]).unwrap();
            assert_eq!(rows.len(), if mode == Team { 2 } else { 1 });
            let buttons = world.get::<Children>(rows[0]).unwrap();
            assert_eq!(world.get::<Text>(buttons[0]).unwrap().0, "TIME LIMIT");
            let actions = buttons
                .iter()
                .filter_map(|id| world.get::<ControlBtn>(id).map(|btn| btn.0))
                .collect::<Vec<_>>();
            if mode == Team {
                assert_eq!(actions, [5, 10, 15].map(AdminAction::TeamTime));
                assert_eq!(
                    world
                        .get::<Text>(world.get::<Children>(rows[1]).unwrap()[0])
                        .unwrap()
                        .0,
                    "WINNING SCORE"
                );
            } else {
                assert_eq!(actions, [5, 10, 15, 0].map(AdminAction::TimeLimit));
            }
        }
    }

    #[test]
    fn round_buttons_show_only_for_modes_with_rounds() {
        // A deathmatch server sends no match state, or a free-for-all clock.
        assert!(!has_rounds(None));
        let mut game = Match {
            mode: net::GameMode::Deathmatch,
            ..default()
        };
        assert!(
            !has_rounds(Some(&game)),
            "a deathmatch has no rounds (#468)"
        );
        for mode in [
            net::GameMode::Team,
            net::GameMode::Elimination,
            net::GameMode::Capture,
            net::GameMode::SearchAndDestroy,
        ] {
            game.mode = mode;
            assert!(has_rounds(Some(&game)), "{mode:?}");
        }
        assert!(
            !net::NO_ROUNDS.contains("--mode"),
            "players cannot pass flags"
        );
    }

    #[test]
    fn a_long_player_name_is_cut_so_its_kick_button_stays_in_line() {
        assert_eq!(roster_name("Sam", 7), "Sam  (id 7)");
        let long = "A".repeat(60);
        let shown = roster_name(&long, 7);
        assert_eq!(shown, format!("{}...  (id 7)", "A".repeat(NAME_CHARS - 3)));
        assert_eq!(
            roster_name(&"é".repeat(40), 1).chars().count(),
            NAME_CHARS + 8
        );
    }

    #[test]
    fn noclip_commands_share_the_menu_state_and_require_admin_rights() {
        let mut c = Controls::default();
        assert_eq!(noclip_command(&mut c, true, "hello"), None);
        assert!(noclip_command(&mut c, false, "/noclip").is_some());
        assert!(!c.noclip);
        noclip_command(&mut c, true, "/noclip");
        assert!(c.noclip);
        noclip_command(&mut c, true, "/noclip on");
        noclip_command(&mut c, true, "/noclip off extra");
        assert!(c.noclip);
        noclip_command(&mut c, true, "/noclip off");
        assert!(!c.noclip);
    }

    #[test]
    fn range_tools_belong_to_the_admin_menu_and_reset_only_offline() {
        use AdminAction::*;
        assert_eq!(
            tools(false, false),
            &[] as &[AdminAction],
            "players get none"
        );
        assert_eq!(
            tools(false, true),
            &[Noclip, Calibration, RedImpacts, Diagnostics, Inspect]
        );
        assert_eq!(
            tools(true, false),
            &[Reveal, ResetRange, Noclip, Calibration, RedImpacts]
        );
        for action in TOOLS {
            assert!(
                ServerControls::default().trigger(action).is_none(),
                "{action:?} is no server command"
            );
        }

        let mut map = Range::layout();
        let (mut p, mut c) = (Player::default(), Controls::default());
        use_tool(Inspect, false, true, false, &mut map, &mut p, &mut c);
        assert!(!c.debug, "an automatic admin grant is insufficient");
        let mut use_as = |action, offline, admin, p: &mut Player, c: &mut Controls| {
            use_tool(action, offline, admin, admin, &mut map, p, c)
        };
        for action in TOOLS {
            assert_eq!(use_as(action, false, false, &mut p, &mut c), None);
        }
        assert_eq!(use_as(Reveal, false, true, &mut p, &mut c), None);
        assert_eq!(use_as(ResetRange, false, true, &mut p, &mut c), None);
        assert!(!c.reveal && !c.debug && !p.calibration);

        p.recoil = 0.4;
        assert!(use_as(Calibration, false, true, &mut p, &mut c).is_some());
        assert!(use_as(Inspect, false, true, &mut p, &mut c).is_some());
        assert!(use_as(Diagnostics, false, true, &mut p, &mut c).is_some());
        assert!(p.calibration && p.recoil == 0. && c.debug && c.diagnostics);
        revoke(false, true, &mut p, &mut c);
        assert!(use_as(Noclip, false, true, &mut p, &mut c).is_some());
        assert!(c.noclip);
        revoke(false, true, &mut p, &mut c);
        assert!(p.calibration && c.debug && c.noclip, "an admin keeps them");
        revoke(false, false, &mut p, &mut c);
        assert!(!c.diagnostics);
        assert!(
            !p.calibration && !c.debug && !c.noclip,
            "signing out turns them off"
        );

        assert!(use_as(Reveal, true, false, &mut p, &mut c).is_some());
        assert!(c.reveal);
        revoke(false, true, &mut p, &mut c);
        assert!(!c.reveal, "online even admins see no hidden soldiers");
        p.ammo = 0;
        p.feet.x += 40.;
        assert_eq!(
            use_as(ResetRange, true, false, &mut p, &mut c).as_deref(),
            Some("Range reset.")
        );
        let spawned = Range::layout().3.spawn(0);
        assert_eq!((p.ammo, p.feet), (spawned.ammo, spawned.feet));
        assert!(c.active);
    }

    #[test]
    fn kicks_confirm_and_target_the_row_player() {
        let mut ctrl = ServerControls {
            roster: vec![(4, "Viper".into()), (9, "Finch".into())],
            ..default()
        };
        assert_eq!(ctrl.trigger(AdminAction::Kick(1)), None);
        assert_eq!(
            ctrl.trigger(AdminAction::Kick(0)),
            None,
            "another row re-arms"
        );
        assert_eq!(
            ctrl.trigger(AdminAction::Kick(0)).as_deref(),
            Some("/kick 4")
        );
    }

    #[test]
    fn minimap_boxes_add_up_and_go_out_as_one_command() {
        let start = Instant::now();
        let ms = |n| start + Duration::from_millis(n);
        let mut ctrl = ServerControls::default();
        assert_eq!(ctrl.due_minimap(EnemyMap::ON, ms(0)), None);
        ctrl.trigger(AdminAction::Sense(Sense::Noise));
        let sent = ctrl.due_minimap(EnemyMap::ON, ms(0)).unwrap();
        assert_eq!(sent, "/minimap los+sensor");
        let live = EnemyMap::parse("los+sensor").unwrap();
        // Two more boxes within the second show at once and are not lost.
        ctrl.trigger(AdminAction::Sense(Sense::Sight));
        ctrl.trigger(AdminAction::Sense(Sense::Noise));
        assert_eq!(ctrl.due_minimap(live, ms(500)), None);
        let shown = ctrl.shown_minimap();
        assert_eq!(Sense::ALL.map(|s| shown.has(s)), [false, true, true]);
        for sense in Sense::ALL {
            let action = AdminAction::Sense(sense);
            let lit = selected(action, None, net::Iff::Off, shown, 3, default());
            assert_eq!(lit, shown.has(sense));
        }
        let sent = ctrl.due_minimap(live, ms(1100));
        assert_eq!(sent.as_deref(), Some("/minimap noise+sensor"));
        for (on, want, at) in [(false, "/minimap off", 2200), (true, "/minimap all", 3300)] {
            ctrl.trigger(AdminAction::Senses(on));
            assert_eq!(ctrl.due_minimap(shown, ms(at)).as_deref(), Some(want));
        }
        assert_eq!(ctrl.due_minimap(EnemyMap::ON, ms(4400)), None);
        assert!(ctrl.pending_minimap.is_none());
    }

    #[test]
    fn environment_buttons_send_server_presets_and_light_the_live_values() {
        let mut controls = ServerControls::default();
        let live = Environment {
            time: TimeOfDay::Night,
            weather: Weather::DenseFog,
            sun: None,
        };
        let lit = |action| selected(action, None, net::Iff::Off, default(), 3, live);
        for time in TimeOfDay::ALL {
            let action = AdminAction::TimeOfDay(time);
            let command = controls.trigger(action).unwrap();
            assert_eq!(
                TimeOfDay::parse(command.strip_prefix("/time ").unwrap()),
                Some(time)
            );
            assert_eq!(lit(action), time == live.time);
        }
        for weather in Weather::ALL {
            let action = AdminAction::Weather(weather);
            let command = controls.trigger(action).unwrap();
            assert_eq!(
                Weather::parse(command.strip_prefix("/weather ").unwrap()),
                Some(weather)
            );
            assert_eq!(lit(action), weather == live.weather);
        }
    }

    #[test]
    fn clock_presses_add_up_and_go_out_no_faster_than_the_server_takes_them() {
        let at = |h: u16, m: u16| TimeOfDay::At(h * 60 + m);
        let start = Instant::now();
        let ms = |n| start + Duration::from_millis(n);
        let mut ctrl = ServerControls::default();
        assert_eq!(ctrl.due_time(TimeOfDay::Dawn, ms(0)), None);
        assert_eq!(ctrl.clock_text(), "06:30");
        assert_eq!(ctrl.trigger(AdminAction::Later), None);
        let sent = ctrl.due_time(TimeOfDay::Dawn, ms(0));
        assert_eq!(sent.as_deref(), Some("/time 07:00"));
        // Three more presses within the second show at once and go as one.
        for _ in 0..3 {
            ctrl.trigger(AdminAction::Later);
        }
        assert_eq!(ctrl.clock_text(), "08:30");
        assert_eq!(ctrl.due_time(at(7, 0), ms(500)), None);
        let sent = ctrl.due_time(at(7, 0), ms(1100));
        assert_eq!(sent.as_deref(), Some("/time 08:30"));
        // Stepping back to the time an order is still changing waits for it.
        for _ in 0..3 {
            ctrl.trigger(AdminAction::Earlier);
        }
        assert_eq!(ctrl.due_time(at(7, 0), ms(1200)), None);
        let sent = ctrl.due_time(at(8, 30), ms(2200));
        assert_eq!(sent.as_deref(), Some("/time 07:00"));
        // Once the server agrees there is nothing left to send.
        assert_eq!(ctrl.due_time(at(7, 0), ms(3300)), None);
        assert!(ctrl.pending_time.is_none());
        // A server that never agrees is asked a few times, not for ever.
        ctrl.trigger(AdminAction::Earlier);
        let sent = (4..20).filter(|&s| ctrl.due_time(at(7, 0), ms(s * 1200)).is_some());
        assert_eq!(sent.count(), usize::from(TIME_SENDS));
        assert_eq!(ctrl.clock_text(), "07:00");
    }

    #[test]
    fn tuning_presses_add_up_and_test_orders_wait_their_turn() {
        let start = Instant::now();
        let ms = |n| start + Duration::from_millis(n);
        let mut ctrl = ServerControls::default();
        let mut live = Tuning::default();
        assert_eq!(ctrl.knob_text(Knob::SprintForward), "16.2 km/h");
        // Quick presses on two values show at once and go out as one command.
        for action in [
            AdminAction::More(Knob::SprintForward),
            AdminAction::More(Knob::SprintForward),
            AdminAction::Less(Knob::Shuffle),
        ] {
            assert_eq!(ctrl.trigger(action), None);
        }
        assert_eq!(ctrl.knob_text(Knob::SprintForward), "17.2 km/h");
        let sent = ctrl.due_test(live, false, ms(0)).unwrap();
        assert_eq!(sent, "/tune sprint=17.2 shuffle=4.6");
        live = live.order(sent.trim_start_matches("/tune")).unwrap();
        // A heal and the ammunition wait out the server's throttle.
        ctrl.trigger(AdminAction::Heal);
        ctrl.trigger(AdminAction::Endless);
        assert_eq!(ctrl.due_test(live, false, ms(500)), None);
        let mut next = |at| ctrl.due_test(live, false, ms(at));
        assert_eq!(next(1100).as_deref(), Some("/heal"));
        assert_eq!(next(2200).as_deref(), Some("/ammo on"));
        assert_eq!(next(3300), None);
        // Two quick clicks end where they began.
        assert_eq!(ctrl.due_test(live, true, ms(3400)), None);
        ctrl.trigger(AdminAction::Endless);
        ctrl.trigger(AdminAction::Endless);
        assert_eq!(
            ctrl.due_test(live, true, ms(4400)).as_deref(),
            Some("/ammo on")
        );
        ctrl.trigger(AdminAction::ResetTuning);
        let sent = ctrl.due_test(live, true, ms(5500));
        assert_eq!(sent.as_deref(), Some("/tune reset"));
        // Every value at its longest still fits the server's line limit.
        for knob in Knob::ALL {
            ctrl.tuned = Some(knob);
            let limit = if knob == Knob::JumpHeight {
                "4.9"
            } else {
                "29.9"
            };
            ctrl.typed = limit.into();
            assert_eq!(ctrl.submit(Field::Knob(knob)), None);
        }
        let asked = ctrl.shown_tuning();
        for at in [6600, 7700] {
            if let Some(sent) = ctrl.due_test(live, true, ms(at)) {
                assert!(sent.len() <= net::chat::LIMIT, "{sent}");
                live = live.order(sent.trim_start_matches("/tune")).unwrap();
            }
        }
        assert_eq!(live, asked);
    }

    #[test]
    fn the_killzone_explains_itself_under_the_pointer() {
        let mut app = App::new();
        app.add_systems(Startup, setup)
            .add_systems(Update, killzone_tip);
        app.update();
        let row = app
            .world_mut()
            .query_filtered::<Entity, With<KillzoneRow>>()
            .single(app.world())
            .unwrap();
        for over in [true, false] {
            app.world_mut()
                .entity_mut(row)
                .insert(hud_style::Hovered(over));
            app.update();
            let mut tips = app.world_mut().query_filtered::<&Node, With<KillzoneTip>>();
            let shown = tips.single(app.world()).unwrap().display == Display::Flex;
            assert_eq!(shown, over);
        }
    }

    #[test]
    fn typed_values_are_checked_and_work_offline_at_once() {
        let mut ctrl = ServerControls::default();
        let mut p = Player::default();
        ctrl.trigger(AdminAction::Type(Knob::JumpHeight));
        assert_eq!(ctrl.field(true), Some(Field::Knob(Knob::JumpHeight)));
        ctrl.typed = "99".into();
        assert_eq!(ctrl.submit(Field::Knob(Knob::JumpHeight)), None);
        assert!(ctrl.feedback.contains("0.1 to 5.0 m"), "{}", ctrl.feedback);
        ctrl.typed = "1.5".into();
        ctrl.submit(Field::Knob(Knob::JumpHeight));
        p.health.hp = 20;
        ctrl.trigger(AdminAction::Endless);
        ctrl.trigger(AdminAction::Heal);
        ctrl.test_offline(&mut p);
        assert_eq!(p.tuning.text(Knob::JumpHeight), "1.5 m");
        assert!(p.endless && p.health.hp == 100);
        assert_eq!(ctrl.knob_text(Knob::JumpHeight), "1.5 m");
    }

    #[test]
    fn the_sun_turns_by_steps_or_a_typed_number_and_returns_to_auto() {
        let start = Instant::now();
        let ms = |n| start + Duration::from_millis(n);
        let mut ctrl = ServerControls {
            auto_sun: 287,
            ..default()
        };
        assert_eq!(ctrl.sun_text(), "287", "where the time of day puts it");
        // Quick presses add up and go out as one.
        assert_eq!(ctrl.trigger(AdminAction::SunOn), None);
        ctrl.trigger(AdminAction::SunOn);
        assert_eq!(ctrl.sun_text(), "300");
        assert_eq!(ctrl.due_sun(None, ms(0)).as_deref(), Some("/sun 300"));
        ctrl.trigger(AdminAction::SunBack);
        assert_eq!(ctrl.due_sun(Some(300), ms(500)), None);
        let sent = ctrl.due_sun(Some(300), ms(1100));
        assert_eq!(sent.as_deref(), Some("/sun 290"));
        assert_eq!(ctrl.due_sun(Some(290), ms(2200)), None);
        assert!(ctrl.pending_sun.is_none());

        ctrl.trigger(AdminAction::SunDegrees);
        assert_eq!(ctrl.field(true), Some(Field::Sun));
        assert!(Field::Sun.takes('9') && !Field::Sun.takes('-'));
        ctrl.typed = "361".into();
        assert_eq!(ctrl.sun_text(), "361_");
        ctrl.submit(Field::Sun);
        assert!(ctrl.aiming && ctrl.pending_sun.is_none());
        ctrl.typed = "45".into();
        ctrl.submit(Field::Sun);
        assert!(!ctrl.aiming);
        let sent = ctrl.due_sun(Some(290), ms(3300));
        assert_eq!(sent.as_deref(), Some("/sun 45"));

        ctrl.trigger(AdminAction::SunAuto);
        assert_eq!(ctrl.sun_text(), "287");
        let sent = ctrl.due_sun(Some(45), ms(4400));
        assert_eq!(sent.as_deref(), Some("/sun auto"));
        // A server that never agrees is asked a few times, not for ever.
        let sent = (5..20).filter(|&s| ctrl.due_sun(Some(45), ms(s * 1200)).is_some());
        assert_eq!(sent.count(), usize::from(TIME_SENDS) - 1);
        assert_eq!(ctrl.sun_text(), "45");
    }

    #[test]
    fn respawns_and_the_sun_also_work_offline() {
        let mut ctrl = ServerControls::default();
        let mut range = Offline::default();
        ctrl.settle_offline(&mut range);
        assert_eq!((range.left(), ctrl.respawns_text().as_str()), (None, "--"));
        assert!(ctrl.respawns_off(AdminAction::Respawns(Respawns::Team(4))));
        ctrl.trigger(AdminAction::Respawns(Respawns::Individual(4)));
        ctrl.trigger(AdminAction::LessRespawns);
        ctrl.trigger(AdminAction::SunDegrees);
        assert_eq!(ctrl.field(true), Some(Field::Sun));
        ctrl.typed = "200".into();
        ctrl.submit(Field::Sun);
        ctrl.settle_offline(&mut range);
        assert_eq!((range.left(), range.sun), (Some(3), Some(200)));
        assert_eq!(ctrl.sun_text(), "200");
        for left in [2, 1, 0, 0] {
            range.spend();
            assert_eq!(range.left(), Some(left));
        }
        // One more on top of those used, then the range starts over.
        ctrl.trigger(AdminAction::MoreRespawns);
        ctrl.trigger(AdminAction::MoreRespawns);
        ctrl.settle_offline(&mut range);
        assert_eq!(range.left(), Some(1));
        range.restart();
        assert_eq!(range.left(), Some(5));
        let mut app = App::new();
        app.init_resource::<ServerControls>()
            .init_resource::<Offline>()
            .insert_resource(crate::sim::Level::Range.build())
            .add_systems(Update, (clock, respawns_view).chain());
        app.world_mut().spawn((ClockText, Text::default()));
        let mut panel = app.world_mut().resource_mut::<ServerControls>();
        panel.trigger(AdminAction::SunOn);
        panel.trigger(AdminAction::Respawns(Respawns::None));
        app.update();
        let kept = app.world().resource::<Offline>();
        assert_eq!((kept.left(), kept.sun), (Some(0), Some(10)));

        ctrl.trigger(AdminAction::Respawns(Respawns::None));
        ctrl.trigger(AdminAction::SunAuto);
        ctrl.settle_offline(&mut range);
        assert_eq!((range.left(), range.sun), (Some(0), None));
        assert_eq!(ctrl.respawns_text(), "0");
    }

    #[test]
    fn a_typed_time_is_checked_before_it_is_sent() {
        let mut ctrl = ServerControls::default();
        assert_eq!(ctrl.clock_text(), "--:--", "a map's own light has no time");
        ctrl.trigger(AdminAction::Clock);
        assert_eq!(ctrl.field(true), Some(Field::Time));
        assert!(Field::Time.takes(':') && !Field::Time.takes('a'));
        ctrl.typed = "25:00".into();
        assert_eq!(ctrl.clock_text(), "25:00_");
        assert_eq!(ctrl.submit(Field::Time), None);
        assert!(ctrl.timing && ctrl.pending_time.is_none());
        ctrl.typed = "5:45".into();
        assert_eq!(ctrl.submit(Field::Time), None);
        assert!(!ctrl.timing);
        let sent = ctrl.due_time(TimeOfDay::Default, Instant::now());
        assert_eq!(sent.as_deref(), Some("/time 05:45"));
    }

    #[test]
    fn team_limit_buttons_send_the_selected_values() {
        let mut controls = ServerControls::default();
        for (action, command) in [
            (AdminAction::TeamTime(5), "/teamtime 5"),
            (AdminAction::TeamKills(50), "/teamkills 50"),
        ] {
            assert_eq!(controls.trigger(action).as_deref(), Some(command));
        }
    }

    #[test]
    fn a_custom_winning_score_is_typed_in_digits_and_sent_once_valid() {
        let mut controls = ServerControls::default();
        assert_eq!(controls.field(true), None);
        assert_eq!(controls.trigger(AdminAction::CustomKills), None);
        assert!(controls.scoring);
        assert_eq!(controls.field(true), Some(Field::WinningScore));
        assert_eq!(controls.field(false), Some(Field::Login), "admins only");
        // Only digits go in, three at most.
        let field = Field::WinningScore;
        assert!(field.takes('7') && !field.takes('-') && !field.takes('a'));
        assert_eq!(field.limit(), 3);
        for refused in ["0", "000"] {
            controls.typed = refused.into();
            assert_eq!(controls.submit(field), None, "{refused}");
            assert!(controls.scoring, "the field stays open to try again");
            assert!(
                controls.feedback.contains("1 to 999"),
                "{}",
                controls.feedback
            );
        }
        controls.typed = "042".into();
        assert_eq!(controls.submit(field).as_deref(), Some("/teamkills 42"));
        assert!(!controls.scoring, "sent: the field closes");
        assert!(controls.typed.is_empty());
        // Changing the password and the score share the keyboard: one at a time.
        controls.trigger(AdminAction::CustomKills);
        controls.trigger(AdminAction::Password);
        assert!(controls.changing && !controls.scoring);
        assert_eq!(controls.field(true), Some(Field::NewPassword));
        controls.trigger(AdminAction::CustomKills);
        assert!(controls.scoring && !controls.changing);

        // The Custom chip lights only while a score off the presets is in force.
        let team = |limit| Match {
            limit,
            mode: net::GameMode::Team,
            ..default()
        };
        let lit = |game: Match, action| {
            selected(
                action,
                Some(&game),
                net::Iff::Names,
                default(),
                2,
                default(),
            )
        };
        assert!(lit(team(42), AdminAction::CustomKills));
        assert!(!lit(team(42), AdminAction::TeamKills(30)));
        assert!(!lit(team(30), AdminAction::CustomKills));
        let deathmatch = Match {
            mode: net::GameMode::Deathmatch,
            ..team(42)
        };
        assert!(!lit(deathmatch, AdminAction::CustomKills));
    }

    #[test]
    fn deathmatch_time_buttons_send_the_limit_at_once() {
        let mut controls = ServerControls::default();
        let sent: Vec<_> = TIME_LIMIT_CHOICES
            .map(|minutes| controls.trigger(AdminAction::TimeLimit(minutes)))
            .into();
        assert_eq!(
            sent,
            [
                "/timelimit 5",
                "/timelimit 10",
                "/timelimit 15",
                "/timelimit off"
            ]
            .map(|c| Some(c.into()))
        );
        let labels = TIME_LIMIT_CHOICES.map(|m| AdminAction::TimeLimit(m).label());
        assert_eq!(labels, ["5 min", "10 min", "15 min", "No limit"]);
    }

    #[test]
    fn added_bots_play_at_the_picked_skill() {
        let mut ctrl = ServerControls::default();
        assert_eq!(ctrl.bot_skill(), 3, "the --bots default");
        assert_eq!(ctrl.trigger(AdminAction::Skill(5)), None);
        assert!(ctrl.feedback.contains("skill 5"), "{}", ctrl.feedback);
        assert_eq!(
            ctrl.trigger(AdminAction::AddBot).as_deref(),
            Some("/bots add 5")
        );
        ctrl.trigger(AdminAction::Skill(1));
        assert_eq!(
            ctrl.trigger(AdminAction::AddBot).as_deref(),
            Some("/bots add 1")
        );
    }

    #[test]
    fn a_lobby_grant_names_its_source_and_guests_learn_how_to_get_one() {
        let mut ctrl = ServerControls::default();
        ctrl.observe(false, true, 1, None);
        ctrl.observe(true, true, 2, Some("Your lobby account is an admin"));
        assert_eq!(ctrl.feedback, "Admin access comes from your lobby account.");
        assert_eq!(ctrl.field(true), None, "no password prompt");
        let mut joined_admin = ServerControls::default();
        joined_admin.observe(true, true, 1, None);
        assert!(joined_admin.feedback.contains("lobby account"));
        let mut by_password = ServerControls {
            password_sent: true,
            ..default()
        };
        by_password.observe(false, true, 1, None);
        by_password.observe(true, true, 2, None);
        assert!(by_password.feedback.contains("until you disconnect"));
        assert!(login_hint(false).contains("sign in"));
        assert!(login_hint(true).contains("not on this server's admin list"));
    }

    #[test]
    fn passwords_go_to_the_server_and_are_cleared() {
        let mut ctrl = ServerControls::default();
        assert_eq!(ctrl.field(false), Some(Field::Login));
        assert_eq!(ctrl.field(true), None);
        assert_eq!(ctrl.trigger(AdminAction::Login), None, "nothing typed");
        ctrl.typed = "admin".into();
        assert_eq!(
            ctrl.trigger(AdminAction::Login).as_deref(),
            Some("/login admin")
        );
        assert!(ctrl.typed.is_empty());
        ctrl.trigger(AdminAction::Password);
        assert_eq!(ctrl.field(true), Some(Field::NewPassword));
        ctrl.typed = "hunter22".into();
        assert_eq!(
            ctrl.submit(Field::NewPassword).as_deref(),
            Some("/password hunter22")
        );
        assert!(!ctrl.changing && ctrl.typed.is_empty());
    }

    #[test]
    fn the_menu_reports_the_login_answer_and_keeps_the_grant() {
        let mut ctrl = ServerControls::default();
        ctrl.observe(false, false, 3, Some("welcome"));
        assert!(ctrl.feedback.is_empty(), "joining is not news");
        ctrl.waiting = Some(3);
        ctrl.observe(false, false, 3, Some("welcome"));
        assert!(ctrl.waiting.is_some(), "no answer yet");
        ctrl.observe(false, false, 4, Some("Wrong admin password."));
        assert_eq!(ctrl.feedback, "Wrong admin password.");
        assert_eq!(ctrl.field(false), Some(Field::Login), "still locked");
        ctrl.waiting = Some(4);
        ctrl.observe(true, false, 5, Some("You is now a server admin."));
        assert!(ctrl.feedback.contains("until you disconnect"));
        assert_eq!(ctrl.field(true), None, "no password prompt");
        ctrl.observe(true, false, 9, Some("anything"));
        assert!(ctrl.feedback.contains("until you disconnect"));
        assert_eq!(ctrl.trigger(AdminAction::Logout), None, "confirm first");
        assert_eq!(
            ctrl.trigger(AdminAction::Logout).as_deref(),
            Some("/logout")
        );
        ctrl.observe(false, false, 10, Some("You is no longer a server admin."));
        assert!(ctrl.feedback.starts_with("Signed out"));
    }
}
