//! In-game HUD settings owned by the client. The resource is a child of
//! `src/client.rs` via `#[path="settings.rs"] mod settings;`.
//!
//! The client calls `pressed` / `just_pressed` / `label` with the *original*
//! KeyCode from the code paths. The setting layer resolves that default to the
//! user's current primary or alternate binding. This keeps call sites readable
//! and lets new actions be added without touching persistence.
//!
//! Persistence lives in `settings.cfg` in the game folder (#102): plain
//! `key = value` lines with readable action and key names, so players can
//! edit it in any text editor. An installed game keeps it beside its
//! executable however it is launched (#598); a development build keeps it in
//! the checkout it runs from. When that folder is not writable the game
//! falls back to `settings.json` in the OS user config directory. The
//! menu system runs in `PreUpdate` before the gameplay input system so the
//! client sees a consistent snapshot every frame.

use super::dynamic_res::Dynamic;
use super::frame_cap;
use super::net;
use super::scene::{AntiAliasing, Detail};
use crate::client::hud_style::{Button, PointerState, Pressed};
use bevy::input::ButtonInput;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Key catalogue
// ---------------------------------------------------------------------------
//
// Only keys that make sense as gameplay bindings are rebindable. F3/Escape and
// Enter/NumpadEnter are reserved by the client (graphics presets, menu, chat)
// and must never leak into a slot.

fn reserved(k: KeyCode) -> bool {
    matches!(
        k,
        KeyCode::F3
            | KeyCode::F8
            | KeyCode::F10
            | KeyCode::F11
            | KeyCode::Escape
            | KeyCode::Enter
            | KeyCode::NumpadEnter
            | KeyCode::Backquote
    )
}

fn allowed_keys() -> &'static [KeyCode] {
    use KeyCode::*;
    &[
        KeyA,
        KeyB,
        KeyC,
        KeyD,
        KeyE,
        KeyF,
        KeyG,
        KeyH,
        KeyI,
        KeyJ,
        KeyK,
        KeyL,
        KeyM,
        KeyN,
        KeyO,
        KeyP,
        KeyQ,
        KeyR,
        KeyS,
        KeyT,
        KeyU,
        KeyV,
        KeyW,
        KeyX,
        KeyY,
        KeyZ,
        Digit0,
        Digit1,
        Digit2,
        Digit3,
        Digit4,
        Digit5,
        Digit6,
        Digit7,
        Digit8,
        Digit9,
        Space,
        ShiftLeft,
        ShiftRight,
        Tab,
        CapsLock,
        ControlLeft,
        ControlRight,
        AltLeft,
        AltRight,
        ArrowUp,
        ArrowDown,
        ArrowLeft,
        ArrowRight,
        Home,
        End,
        PageUp,
        PageDown,
        Insert,
        Delete,
        Backquote,
        Minus,
        Equal,
        BracketLeft,
        BracketRight,
        Semicolon,
        Quote,
        Backslash,
        Comma,
        Period,
        Slash,
    ]
}

fn key_label(k: KeyCode) -> String {
    use KeyCode::*;
    match k {
        KeyA => "A",
        KeyB => "B",
        KeyC => "C",
        KeyD => "D",
        KeyE => "E",
        KeyF => "F",
        KeyG => "G",
        KeyH => "H",
        KeyI => "I",
        KeyJ => "J",
        KeyK => "K",
        KeyL => "L",
        KeyM => "M",
        KeyN => "N",
        KeyO => "O",
        KeyP => "P",
        KeyQ => "Q",
        KeyR => "R",
        KeyS => "S",
        KeyT => "T",
        KeyU => "U",
        KeyV => "V",
        KeyW => "W",
        KeyX => "X",
        KeyY => "Y",
        KeyZ => "Z",
        Digit0 => "0",
        Digit1 => "1",
        Digit2 => "2",
        Digit3 => "3",
        Digit4 => "4",
        Digit5 => "5",
        Digit6 => "6",
        Digit7 => "7",
        Digit8 => "8",
        Digit9 => "9",
        Space => "Space",
        ShiftLeft => "LShift",
        ShiftRight => "RShift",
        Tab => "Tab",
        CapsLock => "Caps",
        ControlLeft => "LCtrl",
        ControlRight => "RCtrl",
        AltLeft => "LAlt",
        AltRight => "RAlt",
        ArrowUp => "Up",
        ArrowDown => "Down",
        ArrowLeft => "Left",
        ArrowRight => "Right",
        Home => "Home",
        End => "End",
        PageUp => "PgUp",
        PageDown => "PgDn",
        Insert => "Ins",
        Delete => "Del",
        Backquote => "`",
        Minus => "-",
        Equal => "=",
        BracketLeft => "[",
        BracketRight => "]",
        Semicolon => ";",
        Quote => "'",
        Backslash => "\\",
        Comma => ",",
        Period => ".",
        Slash => "/",
        _ => return format!("{k:?}"),
    }
    .to_owned()
}

fn key_token(k: KeyCode) -> String {
    format!("{k:?}")
}

fn key_from_token(token: &str) -> Option<KeyCode> {
    allowed_keys()
        .iter()
        .copied()
        .find(|k| key_token(*k) == token)
}

// ---------------------------------------------------------------------------
// Action catalogue
// ---------------------------------------------------------------------------
//
// Every gameplay binding resolved by `pressed(...)` lives here. The client
// passes its *default* KeyCode as the lookup key, so adding a new action is
// a one-line entry plus a call site change.

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Category {
    Movement,
    Weapons,
    Utility,
}

impl Category {
    const ALL: [Category; 3] = [Category::Movement, Category::Weapons, Category::Utility];
    fn label(self) -> &'static str {
        match self {
            Category::Movement => "Movement",
            Category::Weapons => "Weapons",
            Category::Utility => "Utility",
        }
    }
}

struct ActionSpec {
    category: Category,
    name: &'static str,
    detail: &'static str,
    default_primary: KeyCode,
    default_alt: Option<KeyCode>,
}

const ACTIONS: &[ActionSpec] = {
    use KeyCode::*;
    &[
        ActionSpec {
            category: Category::Movement,
            name: "Move forward",
            detail: "Push the camera and rifle forward along the ground plane.",
            default_primary: KeyW,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Movement,
            name: "Move backward",
            detail: "Pull back while keeping the sights aligned.",
            default_primary: KeyS,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Movement,
            name: "Strafe left",
            detail: "Side-step without turning the torso.",
            default_primary: KeyA,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Movement,
            name: "Strafe right",
            detail: "Side-step without turning the torso.",
            default_primary: KeyD,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Movement,
            name: "Sprint",
            detail: "Hold to jog. The rifle lowers and the sights become unusable. Through a scope, hold breath instead.",
            default_primary: ShiftLeft,
            default_alt: Some(ShiftRight),
        },
        ActionSpec {
            category: Category::Movement,
            name: "Shuffle walk",
            detail: "Hold to move slowly and almost silently, standing or crouched. Sprinting overrides it.",
            default_primary: ControlLeft,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Movement,
            name: "Peek left",
            detail: "Hold to lean left around cover. Release to return to center.",
            default_primary: KeyQ,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Movement,
            name: "Peek right",
            detail: "Hold to lean right around cover. Release to return to center.",
            default_primary: KeyE,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Movement,
            name: "Stance up / Jump",
            detail: "Rise one stance step. From standing the next press jumps.",
            default_primary: Space,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Movement,
            name: "Stance down",
            detail: "Lower one stance step from standing to crouch to prone.",
            default_primary: KeyZ,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Weapons,
            name: "Rifle",
            detail: "Bring up the rifle. The mouse wheel cycles through carried weapons.",
            default_primary: Digit1,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Weapons,
            name: "Frag grenade",
            detail: "Hold a frag grenade. Fire throws it; the rifle returns after the last.",
            default_primary: Digit2,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Weapons,
            name: "Launcher",
            detail: "Grenadier only. Hold the kit's 40mm or rocket launcher; fire launches one round.",
            default_primary: Digit3,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Weapons,
            name: "Smoke grenade",
            detail: "Hold a smoke grenade. Fire throws it; it pours out a cloud that hides you.",
            default_primary: Digit4,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Weapons,
            name: "Motion sensor",
            detail: "Hold the motion sensor. Fire sets it down; it shows enemies moving within 25 m on your team's map.",
            default_primary: Digit5,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Weapons,
            name: "Pistol",
            detail: "Draw the M18 pistol. Every soldier carries one with 17 rounds.",
            default_primary: Digit6,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Weapons,
            name: "Reload",
            detail: "Insert a fresh magazine. The animation holds through corrections.",
            default_primary: KeyR,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Weapons,
            name: "Toggle fire mode",
            detail: "Switch between semi-automatic and automatic fire.",
            default_primary: KeyF,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Weapons,
            name: "Flashlight",
            detail: "Switch the light on an M16, M4 or MK12 on or off. While it is on, the wheel sets how wide it shines.",
            default_primary: KeyL,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Weapons,
            name: "Binoculars",
            detail: "Hold the binoculars. Aim to look through them: the wheel zooms, the rangefinder reads the distance and fire marks the spot for your team.",
            default_primary: KeyB,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Weapons,
            name: "Throw grenade",
            detail: "Throw a frag grenade. It bounces and explodes after three seconds.",
            default_primary: KeyG,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Weapons,
            name: "Fire 40mm launcher (offline)",
            detail: "Grenadier only. Fire the underbarrel launcher at the range targets.",
            default_primary: KeyX,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Utility,
            name: "Kit menu",
            detail: "Choose a role and a rifle. Arrow keys and Enter apply, Esc cancels.",
            default_primary: KeyK,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Utility,
            name: "Use door",
            detail: "Open or close the door you look at, within two metres.",
            default_primary: KeyV,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Utility,
            name: "Night vision",
            detail: "Toggle night vision goggles for low-light visibility.",
            default_primary: KeyN,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Utility,
            name: "Scoreboard",
            detail: "Hold to show the match or replay scoreboard.",
            default_primary: Tab,
            default_alt: None,
        },
    ]
};

// ---------------------------------------------------------------------------
// Binding + persistence
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Slot {
    Primary,
    Alt,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Binding {
    primary: KeyCode,
    alt: Option<KeyCode>,
}

/// The name a binding is saved under: the key the action had by default
/// when it was first saved. Fire mode moved from B to F when B became the
/// binoculars (#680), so its saved bindings keep their old name.
fn storage_key(action: &ActionSpec) -> String {
    match action.name {
        "Toggle fire mode" => key_token(KeyCode::KeyB),
        "Binoculars" => "Binoculars".to_owned(),
        _ => key_token(action.default_primary),
    }
}

fn default_bindings() -> Vec<Binding> {
    ACTIONS
        .iter()
        .map(|a| Binding {
            primary: a.default_primary,
            alt: a.default_alt,
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
enum AimInput {
    Key(KeyCode),
    Mouse(MouseButton),
}

impl AimInput {
    fn name(self) -> String {
        match self {
            Self::Key(key) => key_name(key),
            Self::Mouse(MouseButton::Other(number)) => format!("MouseOther{number}"),
            Self::Mouse(button) => format!("Mouse{button:?}"),
        }
    }

    fn parse(name: &str) -> Option<Self> {
        if let Some(key) = key_from_name(name).filter(|key| !reserved(*key)) {
            return Some(Self::Key(key));
        }
        let name = name.to_ascii_lowercase();
        let button = match name.as_str() {
            "mouseleft" => MouseButton::Left,
            "mouseright" => MouseButton::Right,
            "mousemiddle" => MouseButton::Middle,
            "mouseback" => MouseButton::Back,
            "mouseforward" => MouseButton::Forward,
            _ => MouseButton::Other(name.strip_prefix("mouseother")?.parse().ok()?),
        };
        Some(Self::Mouse(button))
    }

    fn label(self) -> String {
        match self {
            Self::Key(key) => key_label(key),
            Self::Mouse(MouseButton::Left) => "Mouse 1".into(),
            Self::Mouse(MouseButton::Right) => "Mouse 2".into(),
            Self::Mouse(MouseButton::Middle) => "Mouse 3".into(),
            Self::Mouse(MouseButton::Back) => "Mouse 4".into(),
            Self::Mouse(MouseButton::Forward) => "Mouse 5".into(),
            Self::Mouse(MouseButton::Other(number)) => format!("Mouse {number}"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
enum AimMode {
    #[default]
    Hold,
    Toggle,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
struct AimBinding {
    primary: AimInput,
    alt: Option<AimInput>,
    mode: AimMode,
}

impl Default for AimBinding {
    fn default() -> Self {
        Self {
            primary: AimInput::Mouse(MouseButton::Right),
            alt: None,
            mode: AimMode::Hold,
        }
    }
}

impl AimBinding {
    fn inputs(self) -> impl Iterator<Item = AimInput> {
        [Some(self.primary), self.alt].into_iter().flatten()
    }

    fn validated(mut self) -> Self {
        let allowed = |input| match input {
            AimInput::Key(key) => !reserved(key) && allowed_keys().contains(&key),
            AimInput::Mouse(_) => true,
        };
        if !allowed(self.primary) {
            self.primary = Self::default().primary;
        }
        self.alt = self.alt.filter(|alt| *alt != self.primary && allowed(*alt));
        self
    }
}

/// Live aim state. An input consumed by a menu, chat or focus change must
/// be released before it can activate aim again.
#[derive(Default)]
pub(super) struct AimState {
    pub active: bool,
    blocked: bool,
}

impl AimState {
    pub fn block(&mut self) {
        self.active = false;
        self.blocked = true;
    }

    fn update(
        &mut self,
        binding: AimBinding,
        keys: &ButtonInput<KeyCode>,
        mouse: &ButtonInput<MouseButton>,
    ) {
        let held = binding.inputs().any(|input| match input {
            AimInput::Key(key) => keys.pressed(key),
            AimInput::Mouse(button) => mouse.pressed(button),
        });
        if self.blocked {
            self.blocked = held;
            return;
        }
        match binding.mode {
            AimMode::Hold => self.active = held,
            AimMode::Toggle => {
                if binding.inputs().any(|input| match input {
                    AimInput::Key(key) => keys.just_pressed(key),
                    AimInput::Mouse(button) => mouse.just_pressed(button),
                }) {
                    self.active = !self.active;
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct AgentSettings {
    pub claude: bool,
    pub review: bool,
    pub skip_preload: bool,
}

#[derive(Serialize, Deserialize, Default)]
struct SavedConfig {
    #[serde(default = "default_sensitivity")]
    sensitivity: f32,
    #[serde(default)]
    invert: bool,
    #[serde(default = "default_volume")]
    volume: f32,
    #[serde(default)]
    bindings: std::collections::BTreeMap<String, StoredBinding>,
    #[serde(default)]
    aim: AimBinding,
    /// Saved as `preset`; see [`migrate_preset`] for the older `graphics`.
    #[serde(default, rename = "preset", deserialize_with = "read_graphics")]
    graphics: Detail,
    /// The folder for downloaded maps and their assets (#197).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    map_cache: Option<PathBuf>,
    /// Record every online match to `replays/` (#255).
    #[serde(default)]
    record_matches: bool,
    /// Teammate names in recordings. Online play always uses the server rule.
    #[serde(default)]
    playback_killcam: bool,
    #[serde(default = "default_replay_iff")]
    replay_iff: net::Iff,
    /// Borderless fullscreen rather than a decorated window (#286).
    #[serde(default = "default_fullscreen")]
    fullscreen: bool,
    /// World-camera anti-aliasing (#171); set only in settings.cfg.
    #[serde(skip)]
    anti_aliasing: AntiAliasing,
    /// Dynamic resolution's target frame rate and floor (#168).
    #[serde(default)]
    dynamic: Dynamic,
    /// Contact-hardening sun shadows, opt-in through settings.cfg.
    #[serde(skip)]
    pcss: bool,
    /// GPU occlusion culling on the world camera (#169); set only in settings.cfg.
    #[serde(skip)]
    occlusion_culling: bool,
    /// Screen-space ambient occlusion on the world camera (#172).
    #[serde(default, deserialize_with = "read_occlusion")]
    ambient_occlusion: Occlusion,
    /// Light shafts through a thin haze around the camera.
    #[serde(default, deserialize_with = "read_shafts")]
    light_shafts: Shafts,
    /// The frame rate cap, or `None` for Unlimited (#615).
    #[serde(default)]
    max_fps: Option<u16>,
    /// Read the mouse's own movement instead of the accelerated system
    /// motion (#126).
    #[serde(default = "default_raw_mouse")]
    raw_mouse: bool,
    #[serde(default)]
    agent: AgentSettings,
    #[serde(default = "scroll_enabled")]
    scroll_weapons: bool,
}

fn scroll_enabled() -> bool {
    true
}

fn default_replay_iff() -> net::Iff {
    net::Iff::Names
}

pub(super) fn replay_iff_label(mode: net::Iff) -> &'static str {
    match mode {
        net::Iff::Names => "Always",
        _ => mode.label(),
    }
}

fn default_fullscreen() -> bool {
    true
}

/// Raw mouse input (#126) reads the mouse's own movement instead of the
/// accelerated system motion. Only macOS adds acceleration to that motion.
pub(super) const RAW_MOUSE: bool = cfg!(target_os = "macos");

fn default_raw_mouse() -> bool {
    RAW_MOUSE
}

/// The ambient occlusion choice (#172). `Auto` follows the graphics preset:
/// on in Balanced and High, off in Performance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Occlusion {
    #[default]
    Auto,
    On,
    Off,
}

impl Occlusion {
    /// Whether the world camera gets ambient occlusion with `detail`.
    pub fn enabled(self, detail: Detail) -> bool {
        match self {
            Self::Auto => !matches!(detail, Detail::Performance),
            Self::On => true,
            Self::Off => false,
        }
    }

    fn token(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::On => "on",
            Self::Off => "off",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        [Self::Auto, Self::On, Self::Off]
            .into_iter()
            .find(|choice| value.eq_ignore_ascii_case(choice.token()))
    }

    fn next(self) -> Self {
        match self {
            Self::Auto => Self::On,
            Self::On => Self::Off,
            Self::Off => Self::Auto,
        }
    }
}

/// Reads the saved choice. Saves from before `Auto` stored a bool and wrote
/// the old default `false` for every player, so `false` means `Auto`.
fn read_occlusion<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Occlusion, D::Error> {
    Ok(match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::Bool(true) => Occlusion::On,
        serde_json::Value::String(value) => Occlusion::parse(&value).unwrap_or_default(),
        _ => Occlusion::Auto,
    })
}

/// The light shaft choice: how finely the haze around the camera is
/// raymarched. `Auto` uses full quality in High and turns off in Balanced
/// and Performance. The haze never hides a player, so
/// a player without it sees no further.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Shafts {
    #[default]
    Auto,
    High,
    Low,
    Off,
}

impl Shafts {
    pub(super) fn token(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::High => "high",
            Self::Low => "low",
            Self::Off => "off",
        }
    }

    pub(super) fn parse(value: &str) -> Option<Self> {
        [Self::Auto, Self::High, Self::Low, Self::Off]
            .into_iter()
            .find(|choice| value.eq_ignore_ascii_case(choice.token()))
    }

    fn next(self) -> Self {
        match self {
            Self::Auto => Self::High,
            Self::High => Self::Low,
            Self::Low => Self::Off,
            Self::Off => Self::Auto,
        }
    }
}

/// Reads the saved choice; anything unknown is `Auto`.
fn read_shafts<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Shafts, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(value.as_str().and_then(Shafts::parse).unwrap_or_default())
}

/// Maps a `graphics` value saved before Balanced existed onto `preset`.
fn migrate_preset(mut json: serde_json::Value) -> serde_json::Value {
    if let Some(object) = json.as_object_mut()
        && !object.contains_key("preset")
        && let Some(old) = object.remove("graphics")
        && let Some(detail) = old.as_str().and_then(Detail::parse_legacy)
    {
        object.insert("preset".into(), detail.label().into());
    }
    json
}

fn read_graphics<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Detail, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(value.as_str().and_then(Detail::parse).unwrap_or_default())
}

fn default_sensitivity() -> f32 {
    1.0
}

fn default_volume() -> f32 {
    1.0
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct StoredBinding {
    primary: String,
    #[serde(default)]
    alt: Option<String>,
}

fn config_path() -> Option<PathBuf> {
    let base = if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))
    } else if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.map(|b| b.join("firstcontact").join("settings.json"))
}

/// The game folder: where `assets/` sits, as the asset loader resolves it.
pub(super) fn game_root() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok();
    if cwd.as_ref().is_some_and(|dir| dir.join("assets").is_dir()) {
        return cwd;
    }
    std::env::current_exe().ok()?.parent().map(PathBuf::from)
}

/// Where recorded matches are saved (#255).
pub(super) fn replays_dir() -> Option<PathBuf> {
    game_root().map(|root| root.join("replays"))
}

/// The folder that keeps `settings.cfg`: an installed game's own folder,
/// where its executable sits beside `assets/`, whatever folder launched it
/// (#598). A development build, whose executable has no `assets/` beside it,
/// keeps the game folder of the checkout it runs from, so CI and test
/// checkouts never share a player's settings.
fn settings_root(exe: Option<PathBuf>, game: Option<PathBuf>) -> Option<PathBuf> {
    let installed = exe
        .as_deref()
        .and_then(std::path::Path::parent)
        .filter(|dir| dir.join("assets").is_dir());
    installed.map(PathBuf::from).or(game)
}

fn text_path() -> Option<PathBuf> {
    settings_root(std::env::current_exe().ok(), game_root()).map(|root| root.join("settings.cfg"))
}

/// `Move forward` becomes `move_forward`.
fn action_id(name: &str) -> String {
    name.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}

/// `KeyW` is written as `W` and `Digit1` as `1`; other keys keep their name.
fn key_name(k: KeyCode) -> String {
    let token = key_token(k);
    match token.strip_prefix("Key").or(token.strip_prefix("Digit")) {
        Some(short) if short.len() == 1 => short.to_owned(),
        _ => token,
    }
}

fn key_from_name(name: &str) -> Option<KeyCode> {
    allowed_keys().iter().copied().find(|&k| {
        name.eq_ignore_ascii_case(&key_name(k)) || name.eq_ignore_ascii_case(&key_token(k))
    })
}

fn to_text(cfg: &SavedConfig) -> String {
    let mut out = String::from(
        "# First Contact settings. Edit with any text editor while the game is closed.\n\
         # Lines starting with # are comments. Delete a line to restore its default.\n\
         # Key names: A-Z, 0-9, Space, Tab, ShiftLeft, ControlLeft, AltLeft, CapsLock,\n\
         # ArrowUp, Home, PageUp, Insert, Delete, Comma, Period, Slash, Semicolon, Quote,\n\
         # Minus, Equal, BracketLeft, Backslash and their Right/other variants.\n\
         # F3, F8, Escape, Enter and ` (Backquote) are reserved.\n\n",
    );
    out += &format!("sensitivity = {:.2}\n", cfg.sensitivity);
    out += &format!("invert_mouse = {}\n", cfg.invert);
    out += &format!("volume = {:.2}\n", cfg.volume);
    out += &format!(
        "# graphics preset: Performance, Balanced or High\npreset = {}\n",
        cfg.graphics.label()
    );
    out += &format!(
        "# ambient occlusion: auto (on in Balanced and High), on or off\nssao = {}\n",
        cfg.ambient_occlusion.token()
    );
    out += &format!(
        "# light shafts: auto (high in High, off in Balanced and Performance), high, low or off\nlight_shafts = {}\n",
        cfg.light_shafts.token()
    );
    out += &format!(
        "# unlimited, 30, 60, 100, 120, 144, 165 or 240\nmax_fps = {}\n",
        frame_cap::token(cfg.max_fps)
    );
    out += &format!("aim_down_sights_mode = {:?}\n", cfg.aim.mode);
    if let Some(dir) = &cfg.map_cache {
        out += &format!("map_cache = {}\n", dir.display());
    }
    out += &format!("record_matches = {}\n", cfg.record_matches);
    out += &format!("replay_iff = {}\n", replay_iff_label(cfg.replay_iff));
    out += &format!(
        "# show the killcam while a demo or replay plays\nplayback_killcam = {}\n",
        cfg.playback_killcam
    );
    out += &format!("fullscreen = {}\n", cfg.fullscreen);
    out += &format!(
        "# msaa (default) or taa, which calms shimmering in motion\nanti_aliasing = {}\n",
        cfg.anti_aliasing.label()
    );
    out += &format!(
        "dynamic_resolution = {}\ndynamic_resolution_min = {}\n",
        cfg.dynamic.target_token(),
        cfg.dynamic.floor
    );
    out += &format!(
        "# Enable variable softness for sun shadows (experimental)\npcss = {}\n",
        cfg.pcss
    );
    out += &format!(
        "# true skips scenery hidden behind walls and terrain (experimental)\nocclusion_culling = {}\n",
        cfg.occlusion_culling
    );
    out += &format!(
        "design_agent = {}\ndesign_preload = {}\ndesign_auto_apply = {}\n",
        if cfg.agent.claude { "Claude" } else { "Codex" },
        !cfg.agent.skip_preload,
        !cfg.agent.review
    );
    out += &format!("scroll_weapons = {}\n", cfg.scroll_weapons);
    if RAW_MOUSE {
        out += &format!("raw_mouse = {}\n", cfg.raw_mouse);
    }
    out += "\n[keys]\n# action = key[, alternate key]\n";
    out += &format!("aim_down_sights = {}", cfg.aim.primary.name());
    if let Some(alt) = cfg.aim.alt {
        out += &format!(", {}", alt.name());
    }
    out += "\n";
    for action in ACTIONS {
        let stored = cfg.bindings.get(&storage_key(action));
        let key = |t: &str| {
            key_from_token(t)
                .map(key_name)
                .unwrap_or_else(|| t.to_owned())
        };
        let primary = stored.map_or_else(|| key_name(action.default_primary), |b| key(&b.primary));
        let alt = match stored {
            Some(b) => b.alt.as_deref().map(key),
            None => action.default_alt.map(key_name),
        };
        out += &format!("{} = {primary}", action_id(action.name));
        if let Some(alt) = alt {
            out += &format!(", {alt}");
        }
        out += "\n";
    }
    out
}

/// Parse `settings.cfg`. Unknown or malformed lines are skipped so one
/// typo never costs a player the rest of their settings.
fn from_text(text: &str) -> SavedConfig {
    let mut cfg = SavedConfig {
        sensitivity: default_sensitivity(),
        invert: false,
        volume: default_volume(),
        bindings: Default::default(),
        aim: AimBinding::default(),
        graphics: Detail::default(),
        map_cache: None,
        record_matches: false,
        playback_killcam: false,
        replay_iff: default_replay_iff(),
        fullscreen: true,
        anti_aliasing: AntiAliasing::Msaa,
        dynamic: Dynamic::default(),
        pcss: false,
        occlusion_culling: false,
        ambient_occlusion: Occlusion::Auto,
        light_shafts: Shafts::Auto,
        max_fps: None,
        raw_mouse: default_raw_mouse(),
        scroll_weapons: true,
        agent: AgentSettings::default(),
    };
    let mut keys = false;
    let (mut ssao, mut legacy_on, mut preset) = (None, false, false);
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            keys = line.eq_ignore_ascii_case("[keys]");
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let (name, value) = (name.trim().to_lowercase(), value.trim());
        if !keys {
            match name.as_str() {
                "sensitivity" => cfg.sensitivity = value.parse().unwrap_or(cfg.sensitivity),
                "invert_mouse" => cfg.invert = value.parse().unwrap_or(cfg.invert),
                "volume" => cfg.volume = value.parse().unwrap_or(cfg.volume),
                "preset" => {
                    cfg.graphics = Detail::parse(value).unwrap_or_default();
                    preset = true;
                }
                // Written before Balanced existed; `preset` wins.
                "graphics" if !preset => {
                    cfg.graphics = Detail::parse_legacy(value).unwrap_or_default()
                }
                "max_fps" => {
                    if let Some(cap) = frame_cap::parse(value) {
                        cfg.max_fps = cap;
                    }
                }
                "ssao" => ssao = Occlusion::parse(value).or(ssao),
                "light_shafts" => cfg.light_shafts = Shafts::parse(value).unwrap_or_default(),
                // Before `ssao`, every file was written with the old default
                // `off`, so only an explicit `on` is still honoured.
                "ambient_occlusion"
                    if value.eq_ignore_ascii_case("on") || value.eq_ignore_ascii_case("true") =>
                {
                    legacy_on = true
                }
                "map_cache" if !value.is_empty() => cfg.map_cache = Some(PathBuf::from(value)),
                "record_matches" => {
                    cfg.record_matches = value.parse().unwrap_or(cfg.record_matches)
                }
                "playback_killcam" => cfg.playback_killcam = value.parse().unwrap_or(false),
                "replay_iff" => {
                    cfg.replay_iff = net::Iff::parse(value).unwrap_or_else(default_replay_iff)
                }
                "fullscreen" => cfg.fullscreen = value.parse().unwrap_or(cfg.fullscreen),
                "anti_aliasing" => {
                    cfg.anti_aliasing = AntiAliasing::parse(value).unwrap_or_default()
                }
                "dynamic_resolution" => {
                    if let Some(fps) = Dynamic::parse_target(value) {
                        cfg.dynamic.fps = fps;
                    }
                }
                "dynamic_resolution_min" => {
                    cfg.dynamic.floor = value.parse().unwrap_or(cfg.dynamic.floor);
                    cfg.dynamic = cfg.dynamic.validated();
                }
                "pcss" => cfg.pcss = value.parse().unwrap_or(false),
                "occlusion_culling" => cfg.occlusion_culling = value.parse().unwrap_or(false),
                "raw_mouse" => cfg.raw_mouse = value.parse().unwrap_or(cfg.raw_mouse),
                "design_agent"
                    if value.eq_ignore_ascii_case("Claude")
                        || value.eq_ignore_ascii_case("Codex") =>
                {
                    cfg.agent.claude = value.eq_ignore_ascii_case("Claude")
                }
                "design_preload" => {
                    if let Ok(v) = value.parse::<bool>() {
                        cfg.agent.skip_preload = !v;
                    }
                }
                "design_auto_apply" => {
                    if let Ok(v) = value.parse::<bool>() {
                        cfg.agent.review = !v;
                    }
                }
                "scroll_weapons" => {
                    cfg.scroll_weapons = value.parse().unwrap_or(cfg.scroll_weapons)
                }
                "aim_down_sights_mode" if value.eq_ignore_ascii_case("toggle") => {
                    cfg.aim.mode = AimMode::Toggle
                }
                "aim_down_sights_mode" if value.eq_ignore_ascii_case("hold") => {
                    cfg.aim.mode = AimMode::Hold
                }
                _ => {}
            }
            continue;
        }
        if name == "aim_down_sights" {
            let mut parts = value.split(',').map(str::trim);
            if let Some(primary) = parts.next().and_then(AimInput::parse) {
                cfg.aim.primary = primary;
                cfg.aim.alt = parts
                    .next()
                    .and_then(AimInput::parse)
                    .filter(|alt| *alt != primary);
            }
            continue;
        }
        let Some(action) = ACTIONS.iter().find(|a| action_id(a.name) == name) else {
            continue;
        };
        let mut parts = value.split(',').map(str::trim);
        let Some(primary) = parts.next().and_then(key_from_name) else {
            continue;
        };
        cfg.bindings.insert(
            storage_key(action),
            StoredBinding {
                primary: key_token(primary),
                alt: parts.next().and_then(key_from_name).map(key_token),
            },
        );
    }
    cfg.ambient_occlusion = ssao.unwrap_or(if legacy_on {
        Occlusion::On
    } else {
        Occlusion::Auto
    });
    migrate_fire_mode(cfg)
}

/// Write `settings.cfg` with the current settings if it is missing, so
/// players find a file to edit after their first launch.
fn write_text_if_missing() {
    if let Some(path) = text_path().filter(|p| !p.exists()) {
        let _ = std::fs::write(path, to_text(&load_saved()));
    }
}

fn load_saved() -> SavedConfig {
    if let Some(text) = text_path().and_then(|p| std::fs::read_to_string(p).ok()) {
        return from_text(&text);
    }
    let Some(path) = config_path() else {
        return SavedConfig {
            sensitivity: 1.0,
            invert: false,
            volume: 1.0,
            bindings: Default::default(),
            aim: AimBinding::default(),
            graphics: Detail::default(),
            map_cache: None,
            record_matches: false,
            playback_killcam: false,
            replay_iff: default_replay_iff(),
            fullscreen: true,
            anti_aliasing: AntiAliasing::Msaa,
            dynamic: Dynamic::default(),
            pcss: false,
            occlusion_culling: false,
            ambient_occlusion: Occlusion::Auto,
            light_shafts: Shafts::Auto,
            max_fps: None,
            raw_mouse: default_raw_mouse(),
            scroll_weapons: true,
            agent: AgentSettings::default(),
        };
    };
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice::<serde_json::Value>(&bytes)
            .map(migrate_preset)
            .and_then(serde_json::from_value::<SavedConfig>)
            .map(migrate_fire_mode)
            .unwrap_or_else(|_| SavedConfig {
                sensitivity: 1.0,
                invert: false,
                volume: 1.0,
                bindings: Default::default(),
                aim: AimBinding::default(),
                graphics: Detail::default(),
                map_cache: None,
                record_matches: false,
                playback_killcam: false,
                replay_iff: default_replay_iff(),
                fullscreen: true,
                anti_aliasing: AntiAliasing::Msaa,
                dynamic: Dynamic::default(),
                pcss: false,
                occlusion_culling: false,
                ambient_occlusion: Occlusion::Auto,
                light_shafts: Shafts::Auto,
                max_fps: None,
                raw_mouse: default_raw_mouse(),
                scroll_weapons: true,
                agent: AgentSettings::default(),
            }),
        Err(_) => SavedConfig {
            sensitivity: 1.0,
            invert: false,
            volume: 1.0,
            bindings: Default::default(),
            aim: AimBinding::default(),
            graphics: Detail::default(),
            map_cache: None,
            record_matches: false,
            playback_killcam: false,
            replay_iff: default_replay_iff(),
            fullscreen: true,
            anti_aliasing: AntiAliasing::Msaa,
            dynamic: Dynamic::default(),
            pcss: false,
            occlusion_culling: false,
            ambient_occlusion: Occlusion::Auto,
            light_shafts: Shafts::Auto,
            max_fps: None,
            raw_mouse: default_raw_mouse(),
            scroll_weapons: true,
            agent: AgentSettings::default(),
        },
    }
}

fn save_config(cfg: &SavedConfig) -> std::io::Result<()> {
    // Tests must not overwrite the developer's own settings file.
    if cfg!(test) {
        return Ok(());
    }
    if let Some(path) = text_path()
        && std::fs::write(&path, to_text(cfg)).is_ok()
    {
        return Ok(());
    }
    let path =
        config_path().ok_or_else(|| std::io::Error::other("no config directory available"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let data = serde_json::to_vec_pretty(cfg)?;
    std::fs::write(path, data)
}

fn bindings_from_saved(cfg: &SavedConfig) -> Vec<Binding> {
    let mut out = default_bindings();
    for (i, action) in ACTIONS.iter().enumerate() {
        if let Some(stored) = cfg.bindings.get(&storage_key(action)) {
            if let Some(k) = key_from_token(&stored.primary).filter(|k| !reserved(*k)) {
                out[i].primary = k;
            }
            out[i].alt = stored
                .alt
                .as_deref()
                .and_then(key_from_token)
                .filter(|k| !reserved(*k));
        }
    }
    out
}

/// Settings saved before the binoculars (#680) list fire mode on B, the
/// binoculars' new default, because every binding is written out. Move fire
/// mode to its new default, F, unless the player has put F to other use.
/// Runs on every loaded file, so a rewritten one keeps the move.
fn migrate_fire_mode(mut cfg: SavedConfig) -> SavedConfig {
    let at = |name: &str| ACTIONS.iter().position(|a| a.name == name);
    let (Some(fire), Some(binoculars)) = (at("Toggle fire mode"), at("Binoculars")) else {
        return cfg;
    };
    let binocular_key = storage_key(&ACTIONS[binoculars]);
    if cfg.bindings.contains_key(&binocular_key) {
        return cfg;
    }
    let bindings = bindings_from_saved(&cfg);
    let taken = |key, except| {
        bindings.iter().enumerate().any(|(i, b)| {
            i != binoculars && i != except && (b.primary == key || b.alt == Some(key))
        }) || cfg.aim.inputs().any(|input| input == AimInput::Key(key))
    };
    let f = ACTIONS[fire].default_primary;
    let migrate = bindings[fire].primary == KeyCode::KeyB && !taken(f, fire);
    if migrate && let Some(stored) = cfg.bindings.get_mut(&storage_key(&ACTIONS[fire])) {
        stored.primary = key_token(f);
    }
    // A custom F binding can leave fire mode on B. Pick a free key for
    // binoculars so a single press never equips them and toggles fire mode.
    let b = ACTIONS[binoculars].default_primary;
    if (taken(b, fire)
        || (!migrate && bindings[fire].primary == b)
        || bindings[fire].alt == Some(b))
        && let Some(&key) = allowed_keys()
            .iter()
            .find(|&&k| !reserved(k) && k != f && !taken(k, binoculars))
    {
        cfg.bindings.insert(
            binocular_key,
            StoredBinding {
                primary: key_token(key),
                alt: None,
            },
        );
    }
    cfg
}

fn saved_from(
    sensitivity: f32,
    invert: bool,
    volume: f32,
    bindings: &[Binding],
    aim: AimBinding,
    graphics: Detail,
) -> SavedConfig {
    let mut map = std::collections::BTreeMap::new();
    for (i, action) in ACTIONS.iter().enumerate() {
        map.insert(
            storage_key(action),
            StoredBinding {
                primary: key_token(bindings[i].primary),
                alt: bindings[i].alt.map(key_token),
            },
        );
    }
    SavedConfig {
        sensitivity,
        invert,
        volume,
        bindings: map,
        aim,
        graphics,
        map_cache: None,
        record_matches: false,
        playback_killcam: false,
        replay_iff: default_replay_iff(),
        fullscreen: true,
        anti_aliasing: AntiAliasing::Msaa,
        dynamic: Dynamic::default(),
        pcss: false,
        occlusion_culling: false,
        ambient_occlusion: Occlusion::Auto,
        light_shafts: Shafts::Auto,
        max_fps: None,
        raw_mouse: default_raw_mouse(),
        scroll_weapons: true,
        agent: AgentSettings::default(),
    }
}

// ---------------------------------------------------------------------------
// Resource
// ---------------------------------------------------------------------------

#[derive(Resource)]
pub(super) struct Settings {
    pub open: bool,
    pub sensitivity: f32,
    pub invert: bool,
    pub raw_mouse: bool,
    pub scroll_weapons: bool,
    pub agent: AgentSettings,
    draft_agent: AgentSettings,
    volume: f32,
    // Active (persisted) state.
    bindings: Vec<Binding>,
    aim: AimBinding,
    graphics: Detail,
    dynamic: Dynamic,
    ambient_occlusion: Occlusion,
    light_shafts: Shafts,
    max_fps: Option<u16>,
    // Draft (uncommitted) state — mirrors active until the user edits.
    draft_sensitivity: f32,
    draft_invert: bool,
    draft_raw_mouse: bool,
    draft_scroll_weapons: bool,
    /// The killcam shows while a demo or replay plays.
    playback_killcam: bool,
    draft_playback_killcam: bool,
    draft_volume: f32,
    draft_bindings: Vec<Binding>,
    draft_aim: AimBinding,
    draft_graphics: Detail,
    draft_dynamic: Dynamic,
    draft_ambient_occlusion: Occlusion,
    draft_light_shafts: Shafts,
    draft_max_fps: Option<u16>,
    /// Applied as soon as it is chosen; see [`Settings::use_map_cache`].
    map_cache: Option<PathBuf>,
    /// Set only in settings.cfg; see [`Settings::record_matches`].
    record_matches: bool,
    replay_iff: net::Iff,
    /// Saved when F11 or Alt+Enter toggles it; see [`Settings::set_fullscreen`].
    fullscreen: bool,
    /// Set only in settings.cfg; see [`Settings::anti_aliasing`].
    anti_aliasing: AntiAliasing,
    pub(super) pcss: bool,
    /// Set only in settings.cfg; see [`Settings::occlusion_culling`].
    occlusion_culling: bool,
    // UI state.
    tab: Tab,
    category: Category,
    selected: Target,
    capturing: Option<(Target, Slot)>,
    status: String,
    status_at: f32, // seconds since start when status was set
    elapsed: f32,
}

impl Default for Settings {
    fn default() -> Self {
        let saved = load_saved();
        let bindings = bindings_from_saved(&saved);
        net::map_cache::choose(saved.map_cache.clone());
        Self {
            open: false,
            sensitivity: saved.sensitivity.clamp(0.1, 4.0),
            invert: saved.invert,
            raw_mouse: saved.raw_mouse,
            scroll_weapons: saved.scroll_weapons,
            agent: saved.agent,
            draft_agent: saved.agent,
            volume: saved.volume.clamp(0., 1.),
            draft_sensitivity: saved.sensitivity.clamp(0.1, 4.0),
            draft_invert: saved.invert,
            draft_raw_mouse: saved.raw_mouse,
            draft_scroll_weapons: saved.scroll_weapons,
            draft_volume: saved.volume.clamp(0., 1.),
            draft_bindings: bindings.clone(),
            bindings,
            aim: saved.aim.validated(),
            draft_aim: saved.aim.validated(),
            graphics: saved.graphics,
            draft_graphics: saved.graphics,
            dynamic: saved.dynamic.validated(),
            draft_dynamic: saved.dynamic.validated(),
            ambient_occlusion: saved.ambient_occlusion,
            draft_ambient_occlusion: saved.ambient_occlusion,
            light_shafts: saved.light_shafts,
            draft_light_shafts: saved.light_shafts,
            max_fps: frame_cap::validated(saved.max_fps),
            draft_max_fps: frame_cap::validated(saved.max_fps),
            map_cache: saved.map_cache,
            record_matches: saved.record_matches,
            playback_killcam: saved.playback_killcam,
            draft_playback_killcam: saved.playback_killcam,
            replay_iff: saved.replay_iff,
            fullscreen: saved.fullscreen,
            anti_aliasing: saved.anti_aliasing,
            pcss: saved.pcss,
            occlusion_culling: saved.occlusion_culling,
            tab: Tab::Controls,
            category: Category::Movement,
            selected: Target::Key(0),
            capturing: None,
            status: String::new(),
            status_at: -10.,
            elapsed: 0.,
        }
    }
}

impl Settings {
    pub(super) fn bound(&self, key: KeyCode) -> bool {
        self.aim.inputs().any(|input| input == AimInput::Key(key))
            || self
                .bindings
                .iter()
                .any(|b| b.primary == key || b.alt == Some(key))
    }
    /// The key that shows the scoreboard, unless another action took it.
    pub(super) fn scoreboard_key(&self) -> Option<KeyCode> {
        let binding = self.bindings[self.index_of(KeyCode::Tab)?];
        [Some(binding.primary), binding.alt]
            .into_iter()
            .flatten()
            .find(|&key| {
                let mut keys = ButtonInput::default();
                keys.press(key);
                self.scoreboard_held(&keys)
            })
    }
    pub(super) fn scoreboard_held(&self, keys: &ButtonInput<KeyCode>) -> bool {
        let index = self.index_of(KeyCode::Tab).unwrap();
        let binding = self.bindings[index];
        // Older settings may already use Tab for another action.
        [Some(binding.primary), binding.alt]
            .into_iter()
            .flatten()
            .any(|key| {
                keys.pressed(key)
                    && !self.aim.inputs().any(|i| i == AimInput::Key(key))
                    && !self
                        .bindings
                        .iter()
                        .enumerate()
                        .any(|(i, b)| i != index && (b.primary == key || b.alt == Some(key)))
            })
    }

    pub fn update_aim(
        &self,
        aim: &mut AimState,
        keys: &ButtonInput<KeyCode>,
        mouse: &ButtonInput<MouseButton>,
    ) {
        aim.update(self.aim, keys, mouse);
    }

    fn index_of(&self, default_key: KeyCode) -> Option<usize> {
        ACTIONS
            .iter()
            .position(|a| a.default_primary == default_key)
    }

    /// `true` while the resolved primary or alternate binding is held.
    pub fn pressed(&self, keys: &ButtonInput<KeyCode>, default_key: KeyCode) -> bool {
        let Some(i) = self.index_of(default_key) else {
            return keys.pressed(default_key);
        };
        let b = &self.bindings[i];
        keys.pressed(b.primary) || b.alt.is_some_and(|k| keys.pressed(k))
    }

    /// `true` only on the tick a mapped key transitions from released to pressed.
    pub fn just_pressed(&self, keys: &ButtonInput<KeyCode>, default_key: KeyCode) -> bool {
        let Some(i) = self.index_of(default_key) else {
            return keys.just_pressed(default_key);
        };
        let b = &self.bindings[i];
        keys.just_pressed(b.primary) || b.alt.is_some_and(|k| keys.just_pressed(k))
    }

    /// Human label for the primary key currently bound to `default_key`.
    pub fn label(&self, default_key: KeyCode) -> String {
        match self.index_of(default_key) {
            Some(i) => key_label(self.bindings[i].primary),
            None => key_label(default_key),
        }
    }

    /// Master volume from 0 (muted) to 1. Follows the slider while the menu is
    /// open, so the player hears a change before applying it.
    #[allow(clippy::misnamed_getters)] // the draft, on purpose: see above
    pub fn volume(&self) -> f32 {
        self.draft_volume
    }

    /// The applied dynamic resolution settings (#168).
    pub fn dynamic(&self) -> Dynamic {
        self.dynamic
    }

    pub fn graphics(&self) -> Detail {
        self.graphics
    }

    /// The applied ambient occlusion choice (#172).
    pub fn ambient_occlusion(&self) -> Occlusion {
        self.ambient_occlusion
    }

    /// The applied light shaft choice.
    pub fn light_shafts(&self) -> Shafts {
        self.light_shafts
    }

    /// The applied frame rate cap, or `None` for Unlimited (#615).
    pub fn max_fps(&self) -> Option<u16> {
        self.max_fps
    }

    pub fn cycle_graphics(&mut self) -> Detail {
        self.graphics.cycle();
        self.draft_graphics = self.graphics;
        self.save_active();
        self.graphics
    }

    /// The cache folder the player chose, if any (#197).
    pub(super) fn map_cache(&self) -> Option<&std::path::Path> {
        self.map_cache.as_deref()
    }

    /// Downloads maps and their assets into `dir` from now on, or into the
    /// platform default for `None`, and saves the choice. A folder that cannot
    /// be created or written to is refused and nothing changes. Files in the
    /// previous folder are kept.
    pub(super) fn use_map_cache(&mut self, dir: Option<PathBuf>) -> Result<(), String> {
        if let Some(dir) = &dir {
            if game_root().is_some_and(|root| dir.starts_with(root.join("assets"))) {
                return Err("Choose a folder outside the game's assets folder.".into());
            }
            net::map_cache::prepare(dir)
                .map_err(|e| format!("Cannot use {}: {e}.", dir.display()))?;
        }
        net::map_cache::choose(dir.clone());
        self.map_cache = dir;
        self.save_active();
        Ok(())
    }

    /// Whether every online match is recorded (#255).
    pub(super) fn record_matches(&self) -> bool {
        self.record_matches
    }

    /// The world camera's anti-aliasing, read at start (#171).
    pub(super) fn anti_aliasing(&self) -> AntiAliasing {
        self.anti_aliasing
    }

    /// Whether to light the world with HDR colour, bloom and baked bounce
    /// light: the High preset, read at start. A preset switch in the menu
    /// takes effect after a restart, because the render path changes.
    pub(super) fn enhanced_lighting(&self) -> bool {
        // Lets a scripted capture compare both on one preset.
        std::env::var("FC_LIGHTING").map_or(self.graphics == Detail::High, |v| {
            v.eq_ignore_ascii_case("enhanced")
        })
    }

    /// Whether the world camera skips hidden scenery, read at start (#169).
    pub(super) fn occlusion_culling(&self) -> bool {
        self.occlusion_culling
    }

    /// Whether the game runs borderless fullscreen (#286).
    pub(super) fn fullscreen(&self) -> bool {
        self.fullscreen
    }

    /// Whether demos and replays show the killcam.
    pub(super) fn playback_killcam(&self) -> bool {
        self.playback_killcam
    }

    pub(super) fn toggle_playback_killcam(&mut self) {
        self.playback_killcam = !self.playback_killcam;
        self.draft_playback_killcam = self.playback_killcam;
        self.save_active();
    }

    pub(super) fn replay_iff(&self) -> net::Iff {
        self.replay_iff
    }

    pub(super) fn cycle_replay_iff(&mut self) {
        use net::Iff::*;
        self.replay_iff = match self.replay_iff {
            Names => LineOfSight,
            LineOfSight => Reticle,
            Reticle => Off,
            Off => Names,
        };
        self.save_active();
    }

    /// Remember the window mode for the next start.
    pub(super) fn set_fullscreen(&mut self, on: bool) {
        if self.fullscreen != on {
            self.fullscreen = on;
            self.save_active();
        }
    }

    pub(super) fn storage_open(&self) -> bool {
        self.open && self.tab == Tab::Storage
    }

    pub(super) fn set_status(&mut self, text: impl Into<String>) {
        self.status = text.into();
        self.status_at = self.elapsed;
    }

    fn apply(&mut self) {
        self.sensitivity = self.draft_sensitivity.clamp(0.1, 4.0);
        self.invert = self.draft_invert;
        self.raw_mouse = self.draft_raw_mouse;
        self.scroll_weapons = self.draft_scroll_weapons;
        self.playback_killcam = self.draft_playback_killcam;
        self.agent = self.draft_agent;
        self.volume = self.draft_volume;
        self.bindings = self.draft_bindings.clone();
        self.aim = self.draft_aim;
        self.graphics = self.draft_graphics;
        self.dynamic = self.draft_dynamic;
        self.ambient_occlusion = self.draft_ambient_occlusion;
        self.light_shafts = self.draft_light_shafts;
        self.max_fps = self.draft_max_fps;
        self.save_active();
    }

    fn save_active(&mut self) {
        match save_config(&self.saved()) {
            Ok(()) => self.set_status("Saved."),
            Err(err) => self.set_status(format!("Save failed: {err}")),
        }
    }

    /// The active settings as `settings.cfg` stores them.
    fn saved(&self) -> SavedConfig {
        let mut saved = saved_from(
            self.sensitivity,
            self.invert,
            self.volume,
            &self.bindings,
            self.aim,
            self.graphics,
        );
        saved.map_cache = self.map_cache.clone();
        saved.record_matches = self.record_matches;
        saved.playback_killcam = self.playback_killcam;
        saved.replay_iff = self.replay_iff;
        saved.fullscreen = self.fullscreen;
        saved.anti_aliasing = self.anti_aliasing;
        saved.dynamic = self.dynamic;
        saved.pcss = self.pcss;
        saved.occlusion_culling = self.occlusion_culling;
        saved.ambient_occlusion = self.ambient_occlusion;
        saved.light_shafts = self.light_shafts;
        saved.max_fps = self.max_fps;
        saved.raw_mouse = self.raw_mouse;
        saved.scroll_weapons = self.scroll_weapons;
        saved.agent = self.agent;
        saved
    }

    /// Closes the menu the normal way, with Esc (#598): the volume, which
    /// plays as it is dragged, stays where the player left it and is saved
    /// once; every other draft is discarded as before. A failed save stays
    /// on the status line, which shows when the menu opens again.
    fn leave(&mut self) {
        let failed = if self.draft_volume == self.volume {
            None
        } else {
            self.volume = self.draft_volume;
            self.save_active();
            Some(self.status.clone()).filter(|status| status.starts_with("Save failed"))
        };
        self.cancel();
        if let Some(status) = failed {
            warn!("Could not save the volume: {status}");
            self.set_status(status);
        }
        self.open = false;
    }

    fn cancel(&mut self) {
        self.draft_sensitivity = self.sensitivity;
        self.draft_invert = self.invert;
        self.draft_raw_mouse = self.raw_mouse;
        self.draft_scroll_weapons = self.scroll_weapons;
        self.draft_playback_killcam = self.playback_killcam;
        self.draft_agent = self.agent;
        self.draft_volume = self.volume;
        self.draft_bindings = self.bindings.clone();
        self.draft_aim = self.aim;
        self.draft_graphics = self.graphics;
        self.draft_dynamic = self.dynamic;
        self.draft_ambient_occlusion = self.ambient_occlusion;
        self.draft_light_shafts = self.light_shafts;
        self.draft_max_fps = self.max_fps;
        self.capturing = None;
        self.status.clear();
    }

    fn restore_defaults(&mut self) {
        self.draft_bindings = default_bindings();
        self.draft_aim = AimBinding::default();
        self.draft_graphics = Detail::default();
        self.draft_dynamic = Dynamic::default();
        self.draft_ambient_occlusion = Occlusion::Auto;
        self.draft_light_shafts = Shafts::Auto;
        self.draft_max_fps = None;
        self.draft_sensitivity = 1.0;
        self.draft_invert = false;
        self.draft_raw_mouse = default_raw_mouse();
        self.draft_scroll_weapons = true;
        self.draft_playback_killcam = false;
        self.draft_agent = AgentSettings::default();
        self.draft_volume = 1.0;
        self.capturing = None;
        self.set_status("Defaults restored. Apply to save.");
    }

    fn draft_changed(&self) -> bool {
        self.draft_sensitivity != self.sensitivity
            || self.draft_invert != self.invert
            || self.draft_raw_mouse != self.raw_mouse
            || self.draft_scroll_weapons != self.scroll_weapons
            || self.draft_playback_killcam != self.playback_killcam
            || self.draft_agent != self.agent
            || self.draft_volume != self.volume
            || self.draft_bindings != self.bindings
            || self.draft_aim != self.aim
            || self.draft_graphics != self.graphics
            || self.draft_dynamic != self.dynamic
            || self.draft_ambient_occlusion != self.ambient_occlusion
            || self.draft_light_shafts != self.light_shafts
            || self.draft_max_fps != self.max_fps
    }

    /// Assign `new_key` into (`index`, `slot`) in the draft. Collisions with
    /// another binding resolve by:
    ///  * primary↔primary: the two actions swap primaries
    ///  * primary↔alt: the other action's alt is cleared
    ///  * alt↔alt: the other action's alt is cleared
    ///  * alt → another primary: refused (primary cannot become empty)
    fn assign(&mut self, index: usize, slot: Slot, new_key: KeyCode) -> Result<(), String> {
        if reserved(new_key) {
            return Err(format!(
                "{} is reserved. Choose another key.",
                key_label(new_key)
            ));
        }
        if self
            .draft_aim
            .inputs()
            .any(|input| input == AimInput::Key(new_key))
        {
            return Err("Already bound to Aim down sights.".into());
        }
        let previous = match slot {
            Slot::Primary => Some(self.draft_bindings[index].primary),
            Slot::Alt => self.draft_bindings[index].alt,
        };
        // Same slot, no-op.
        if match slot {
            Slot::Primary => self.draft_bindings[index].primary == new_key,
            Slot::Alt => self.draft_bindings[index].alt == Some(new_key),
        } {
            return Ok(());
        }
        // Resolve conflicts with every other binding.
        #[allow(clippy::needless_range_loop)] // draft_bindings[i] changes in the loop
        for i in 0..self.draft_bindings.len() {
            if i == index {
                continue;
            }
            let other = self.draft_bindings[i];
            if other.primary == new_key {
                match (slot, previous) {
                    (Slot::Primary, Some(prev)) => {
                        // Trade primaries.
                        self.draft_bindings[i].primary = prev;
                        self.set_status(format!("Swapped primary with “{}”.", ACTIONS[i].name));
                    }
                    _ => {
                        return Err(format!("Already primary for “{}”.", ACTIONS[i].name));
                    }
                }
            }
            if self.draft_bindings[i].alt == Some(new_key) {
                self.draft_bindings[i].alt = None;
            }
        }
        match slot {
            Slot::Primary => self.draft_bindings[index].primary = new_key,
            Slot::Alt => self.draft_bindings[index].alt = Some(new_key),
        }
        Ok(())
    }

    fn assign_aim(&mut self, slot: Slot, input: AimInput) -> Result<(), String> {
        if let AimInput::Key(key) = input {
            if reserved(key) {
                return Err(format!(
                    "{} is reserved. Choose another key.",
                    key_label(key)
                ));
            }
            if let Some(i) = self
                .draft_bindings
                .iter()
                .position(|b| b.primary == key || b.alt == Some(key))
            {
                return Err(format!("Already bound to “{}”.", ACTIONS[i].name));
            }
        }
        match slot {
            Slot::Primary => {
                self.draft_aim.primary = input;
                if self.draft_aim.alt == Some(input) {
                    self.draft_aim.alt = None;
                }
            }
            Slot::Alt if self.draft_aim.primary == input => {
                return Err("Already the primary aim binding.".into());
            }
            Slot::Alt => self.draft_aim.alt = Some(input),
        }
        Ok(())
    }

    fn clear_alt(&mut self, index: usize) {
        self.draft_bindings[index].alt = None;
        self.set_status("Alternate cleared.");
    }

    fn category_actions(&self, category: Category) -> impl Iterator<Item = usize> + '_ {
        ACTIONS
            .iter()
            .enumerate()
            .filter(move |(_, a)| a.category == category)
            .map(|(i, _)| i)
    }
}

// ---------------------------------------------------------------------------
// UI colour palette (dark forest / amber)
// ---------------------------------------------------------------------------

pub(super) mod pal {
    use bevy::prelude::Color;
    pub const BACKDROP: Color = Color::srgba(0.015, 0.025, 0.022, 0.86);
    pub const PANEL: Color = super::super::hud_style::MENU_PANEL;
    pub const PANEL_DEEP: Color = Color::srgba(0.038, 0.050, 0.046, 1.0);
    pub const PANEL_HEADER: Color = Color::srgba(0.045, 0.058, 0.054, 1.0);
    pub const ROW: Color = Color::srgba(0.070, 0.088, 0.080, 1.0);
    pub const ROW_ALT: Color = Color::srgba(0.058, 0.074, 0.067, 1.0);
    pub const ROW_SELECTED: Color = Color::srgba(0.145, 0.108, 0.048, 1.0);
    pub const ROW_HOVER: Color = Color::srgba(0.104, 0.090, 0.056, 1.0);
    pub const KEY_BG: Color = Color::srgba(0.027, 0.036, 0.033, 1.0);
    pub const KEY_BORDER: Color = Color::srgba(0.42, 0.44, 0.40, 1.0);
    pub const AMBER: Color = super::super::hud_style::MENU_TITLE;
    pub const AMBER_DIM: Color = Color::srgb(0.75, 0.48, 0.18);
    pub const AMBER_SOFT: Color = Color::srgba(0.90, 0.62, 0.26, 1.0);
    pub const TEXT: Color = super::super::hud_style::MENU_TEXT;
    pub const TEXT_MUTED: Color = Color::srgb(0.64, 0.73, 0.68);
    pub const TEXT_FAINT: Color = Color::srgb(0.38, 0.43, 0.40);
    pub const APPLY_DISABLED: Color = Color::srgba(0.26, 0.26, 0.24, 1.0);
}

// ---------------------------------------------------------------------------
// UI markers
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Target {
    Key(usize),
    Aim,
}

impl Target {
    fn name(self) -> &'static str {
        match self {
            Self::Key(i) => ACTIONS[i].name,
            Self::Aim => "Aim down sights",
        }
    }

    fn detail(self) -> &'static str {
        match self {
            Self::Key(i) => ACTIONS[i].detail,
            Self::Aim => {
                "Aim with a keyboard key or mouse button. Click Hold or Toggle to change mode. Right-click the alternate binding to clear it."
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Controls,
    Graphics,
    Storage,
    Agent,
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Self::Controls => "CONTROLS",
            Self::Graphics => "GRAPHICS",
            Self::Storage => "STORAGE",
            Self::Agent => "AGENT",
        }
    }
}

#[derive(Component)]
struct TabButton(Tab);
#[derive(Component)]
struct TabPanel(Tab);
#[derive(Component)]
struct PresetButton(Detail);
/// Turns ambient occlusion on or off in the draft (#172).
#[derive(Component)]
pub(super) struct OcclusionButton;
#[derive(Component)]
pub(super) struct OcclusionLabel;
/// Cycles the light shaft quality in the draft.
#[derive(Component)]
pub(super) struct ShaftsButton;
#[derive(Component)]
pub(super) struct ShaftsLabel;
/// Picks a frame rate cap in the draft (#615).
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct MaxFpsButton(Option<u16>);
#[derive(Component)]
pub(super) struct Root;
#[derive(Component)]
struct CategoryTab(Category);
#[derive(Component)]
struct CategoryTabLabel;
#[derive(Component)]
struct CategoryGroup(Category);
#[derive(Component)]
struct RowButton(Target);
#[derive(Component)]
struct RowLabel(Target); // text next to selection chevron
#[derive(Component)]
struct SlotButton {
    target: Target,
    slot: Slot,
}
#[derive(Component)]
struct SlotLabel {
    target: Target,
    slot: Slot,
}
/// Cycles a dynamic resolution setting in the draft (#168).
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum DynamicButton {
    Target,
    Floor,
}

#[derive(Component)]
pub(super) struct DynamicLabel(DynamicButton);

impl DynamicButton {
    fn label(self, d: Dynamic) -> String {
        match self {
            Self::Target => format!("Target: {}", d.target_label()),
            Self::Floor => format!("Minimum: {}", d.floor_label()),
        }
    }
}

/// Cycles the dynamic resolution draft and shows it; Apply saves it.
pub(super) fn dynamic_controls(
    mut s: ResMut<Settings>,
    buttons: Query<&DynamicButton, Added<Pressed>>,
    mut labels: Query<(&DynamicLabel, &mut Text)>,
) {
    if !s.open {
        return;
    }
    for button in &buttons {
        match button {
            DynamicButton::Target => s.draft_dynamic.next_target(),
            DynamicButton::Floor => s.draft_dynamic.next_floor(),
        }
    }
    for (DynamicLabel(kind), mut text) in &mut labels {
        let label = kind.label(s.draft_dynamic);
        if text.0 != label {
            text.0 = label;
        }
    }
}

#[derive(Component)]
struct DetailTitle;
#[derive(Component)]
struct DetailDescription;
#[derive(Component)]
struct DetailKeyChip;
#[derive(Component)]
struct DetailPeek;
#[derive(Component)]
struct SensValue;
#[derive(Component)]
struct SensFill;
#[derive(Component)]
struct SensMinus;
#[derive(Component)]
struct SensPlus;
#[derive(Component)]
struct VolumeValue;
#[derive(Component)]
struct VolumeFill;
#[derive(Component)]
struct VolumeMinus;
#[derive(Component)]
struct VolumePlus;
#[derive(Component)]
struct InvertButton;
#[derive(Component)]
struct InvertLabel;
#[derive(Component, Clone, Copy)]
enum MouseToggle {
    Raw,
    Scroll,
    /// The killcam in demos and replays.
    Killcam,
}
#[derive(Component)]
struct MouseToggleLabel(MouseToggle);
#[derive(Component)]
struct RawMouseNote;
#[derive(Component)]
struct DefaultsBtn;
#[derive(Component)]
struct CancelBtn;
#[derive(Component)]
struct ApplyBtn;
#[derive(Component)]
struct StatusLabel;
#[derive(Component)]
struct CaptureBanner;
#[derive(Component)]
struct CaptureHint;
#[derive(Component)]
struct AimModeButton;
#[derive(Component)]
struct AimModeLabel;

// ---------------------------------------------------------------------------
// Small helpers for building styled nodes
// ---------------------------------------------------------------------------

pub(super) fn text_small(s: &str, color: Color, size: f32) -> impl Bundle {
    (
        Text::new(s),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    )
}

// ---------------------------------------------------------------------------
// Startup: build the full-screen HUD. All rows for all categories are spawned
// once; the menu system toggles visibility to match the active category.
// ---------------------------------------------------------------------------

pub(super) fn setup(mut commands: Commands) {
    commands
        .spawn((
            Root,
            GlobalZIndex(40),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            },
            BackgroundColor(pal::BACKDROP),
        ))
        .with_children(build_panel);
}

fn build_panel(root: &mut ChildSpawnerCommands) {
    root.spawn((
        Node {
            width: percent(96),
            height: percent(94),
            max_width: px(1180),
            max_height: px(760),
            min_height: px(520),
            flex_direction: FlexDirection::Column,
            ..default()
        },
        BackgroundColor(pal::PANEL),
        super::hud_style::panel_outline(super::hud_style::BORDER_NORMAL),
    ))
    .with_children(|panel| {
        build_header(panel);
        build_body(panel);
        build_graphics(panel);
        build_storage(panel);
        build_agent(panel);
        build_footer(panel);
    });
}

fn build_header(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((
            Node {
                width: percent(100),
                padding: UiRect::axes(px(20), px(12)),
                column_gap: px(28),
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(pal::PANEL_HEADER),
        ))
        .with_children(|header| {
            header.spawn(text_small("/// FIRST CONTACT", pal::AMBER, 15.));
            header
                .spawn(Node {
                    flex_grow: 1.,
                    column_gap: px(18),
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|tabs| {
                    for tab in [Tab::Controls, Tab::Graphics, Tab::Storage, Tab::Agent] {
                        tabs.spawn((
                            TabButton(tab),
                            Button,
                            Node {
                                padding: UiRect::axes(px(14), px(6)),
                                ..default()
                            },
                            BackgroundColor(pal::PANEL_DEEP),
                        ))
                        .with_child(text_small(
                            tab.label(),
                            pal::AMBER,
                            13.,
                        ));
                    }
                });
            header
                .spawn((
                    Node {
                        padding: UiRect::axes(px(10), px(5)),
                        ..default()
                    },
                    BackgroundColor(pal::PANEL_DEEP),
                ))
                .with_children(|chip| {
                    chip.spawn(text_small("ESC", pal::TEXT_MUTED, 12.));
                });
        });
}

fn build_body(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((
            TabPanel(Tab::Controls),
            Node {
                width: percent(100),
                flex_grow: 1.,
                flex_direction: FlexDirection::Row,
                ..default()
            },
        ))
        .with_children(|body| {
            build_sidebar(body);
            build_middle(body);
            build_details(body);
        });
}

fn build_graphics(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((
            TabPanel(Tab::Graphics),
            Node {
                width: percent(100),
                flex_grow: 1.,
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(px(28), px(10)),
                row_gap: px(4),
                display: Display::None,
                ..default()
            },
            BackgroundColor(pal::PANEL),
        ))
        .with_children(|body| {
            body.spawn(text_small("Graphics preset", pal::AMBER, 20.));
            body.spawn(text_small(
                "Choose the 3D rendering quality. UI and menus keep their full resolution.",
                pal::TEXT_MUTED,
                13.,
            ));
            for (detail, description) in [
                (
                    Detail::High,
                    "Full window resolution, 4096 px shadows, light shafts, HDR and bloom. \
                     HDR applies after a restart.",
                ),
                (
                    Detail::Balanced,
                    "Up to 4.6 megapixels, 2048 px shadows and light ambient occlusion.",
                ),
                (
                    Detail::Performance,
                    "Up to 2.3 megapixels, 2048 px shadows and no ambient occlusion.",
                ),
            ] {
                body.spawn((
                    PresetButton(detail),
                    Button,
                    Node {
                        padding: UiRect::axes(px(18), px(6)),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(6),
                        ..default()
                    },
                    BackgroundColor(pal::ROW),
                ))
                .with_children(|card| {
                    card.spawn(text_small(detail.label(), pal::AMBER, 17.));
                    card.spawn(text_small(description, pal::TEXT, 13.));
                });
            }
            body.spawn(text_small("Dynamic resolution", pal::AMBER, 17.));
            body.spawn(text_small(
                "Lowers the 3D resolution under load to hold a frame rate, down to a minimum. \
                 The HUD stays sharp. A frame rate held down by the CPU keeps full resolution.",
                pal::TEXT_MUTED,
                13.,
            ));
            body.spawn(Node {
                column_gap: px(10),
                ..default()
            })
            .with_children(|row| {
                for kind in [DynamicButton::Target, DynamicButton::Floor] {
                    row.spawn((
                        kind,
                        Button,
                        Node {
                            padding: UiRect::axes(px(16), px(6)),
                            ..default()
                        },
                        BackgroundColor(pal::ROW),
                    ))
                    .with_children(|button| {
                        button.spawn((DynamicLabel(kind), text_small("", pal::TEXT, 14.)));
                    });
                }
            });
            body.spawn(text_small(
                "Apply to use and save the selected preset. F3 cycles presets during gameplay.",
                pal::TEXT_MUTED,
                13.,
            ));
            body.spawn(text_small("Ambient occlusion", pal::AMBER, 17.));
            body.spawn(text_small(
                "Darkens shade where surfaces meet: under boots, round props and in wall \
                 corners. Auto turns it on in Balanced and High. Replaces 4x MSAA with SMAA \
                 and costs GPU time.",
                pal::TEXT_MUTED,
                13.,
            ));
            body.spawn((
                OcclusionButton,
                Button,
                Node {
                    padding: UiRect::axes(px(16), px(6)),
                    align_self: AlignSelf::FlexStart,
                    ..default()
                },
                BackgroundColor(pal::ROW),
            ))
            .with_children(|button| {
                button.spawn((OcclusionLabel, text_small("", pal::TEXT, 14.)));
            });
            body.spawn(text_small("Light shafts", pal::AMBER, 17.));
            body.spawn(text_small(
                "Sunlight shines through trees, windows and archways, strongest at dawn \
                 and sunset. The haze never hides a player. Auto uses full quality in High \
                 and turns shafts off in Balanced and Performance.",
                pal::TEXT_MUTED,
                13.,
            ));
            body.spawn((
                ShaftsButton,
                Button,
                Node {
                    padding: UiRect::axes(px(16), px(6)),
                    align_self: AlignSelf::FlexStart,
                    ..default()
                },
                BackgroundColor(pal::ROW),
            ))
            .with_children(|button| {
                button.spawn((ShaftsLabel, text_small("", pal::TEXT, 14.)));
            });
            body.spawn(text_small("Max FPS", pal::AMBER, 17.));
            body.spawn(text_small(
                "Caps the frame rate to save power and heat, or to hold an even pace.",
                pal::TEXT_MUTED,
                13.,
            ));
            body.spawn(Node {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                column_gap: px(8),
                row_gap: px(8),
                ..default()
            })
            .with_children(|row| {
                for cap in frame_cap::CAPS {
                    row.spawn((
                        MaxFpsButton(cap),
                        Button,
                        Node {
                            padding: UiRect::axes(px(14), px(6)),
                            ..default()
                        },
                        BackgroundColor(pal::ROW),
                    ))
                    .with_children(|button| {
                        button.spawn(text_small(&frame_cap::label(cap), pal::TEXT, 14.));
                    });
                }
            });
            body.spawn((
                StatusLabel,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(12.),
                    ..default()
                },
                TextColor(pal::AMBER_SOFT),
            ));
        });
}

#[derive(Component, Clone, Copy)]
enum AgentOption {
    Claude,
    SkipPreload,
    Review,
}
impl AgentOption {
    fn value(self, prefs: &mut AgentSettings) -> &mut bool {
        match self {
            Self::Claude => &mut prefs.claude,
            Self::SkipPreload => &mut prefs.skip_preload,
            Self::Review => &mut prefs.review,
        }
    }
}

#[derive(Component)]
struct AgentChoice(AgentOption, bool);

fn build_agent(panel: &mut ChildSpawnerCommands) {
    panel.spawn((TabPanel(Tab::Agent),Node{
        width:percent(100),flex_grow:1.,flex_direction:FlexDirection::Column,
        padding:UiRect::axes(px(28),px(20)),row_gap:px(12),display:Display::None,..default()
    },BackgroundColor(pal::PANEL))).with_children(|body|{
        body.spawn(text_small("F7   /   MAP DESIGNER",pal::AMBER,16.));
        body.spawn(text_small("Launch First Contact Designer to use your signed-in CLI. Requests include your pin and nearby map geometry.",pal::TEXT_MUTED,13.));
        for (setting,name,options,hint) in [
            (AgentOption::Claude,"Default agent",["Codex","Claude"],"Cmd+P or Ctrl+P in F7 switches agents for this session."),
            (AgentOption::SkipPreload,"Design guide",["On launch","First request"],"On launch uses one agent turn to prepare the next Designer session."),
            (AgentOption::Review,"Agent edits",["Automatic","Review first"],"Automatic applies edits immediately. Review first waits for Enter in F7."),
        ] {
            body.spawn((Node{width:percent(100),align_items:AlignItems::Center,padding:UiRect::all(px(14)),column_gap:px(10),..default()},BackgroundColor(pal::PANEL_DEEP))).with_children(|row|{
                row.spawn(Node{flex_direction:FlexDirection::Column,flex_grow:1.,flex_basis:px(0),row_gap:px(5),..default()}).with_children(|copy|{
                    copy.spawn(text_small(name,pal::TEXT,15.));
                    copy.spawn(text_small(hint,pal::TEXT_MUTED,12.));
                });
                for (i,label) in options.iter().enumerate(){
                    row.spawn((Button, AgentChoice(setting,i==1),Node{width:px(134),justify_content:JustifyContent::Center,padding:UiRect::axes(px(6),px(10)),..default()},BackgroundColor(pal::ROW))).with_child(text_small(label,pal::TEXT,14.));
                }
            });
        }
        body.spawn(text_small("Apply saves your preferences on this computer. Agent credentials stay in the CLI.",pal::TEXT_MUTED,12.));
    });
}

fn agent_controls(
    mut s: ResMut<Settings>,
    mut buttons: Query<(PointerState, &AgentChoice, &mut BackgroundColor)>,
) {
    if !s.open || s.tab != Tab::Agent {
        return;
    }
    for (interaction, AgentChoice(option, value), _) in &buttons {
        if interaction.pressed() {
            *option.value(&mut s.draft_agent) = *value;
        }
    }
    let mut prefs = s.draft_agent;
    for (interaction, AgentChoice(option, value), mut bg) in &mut buttons {
        let color = if *option.value(&mut prefs) == *value {
            pal::ROW_SELECTED
        } else if interaction.hovered() {
            pal::ROW_HOVER
        } else {
            pal::ROW
        };
        if bg.0 != color {
            bg.0 = color;
        }
    }
}

fn build_storage(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((
            TabPanel(Tab::Storage),
            Node {
                width: percent(100),
                flex_grow: 1.,
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(px(28), px(24)),
                row_gap: px(12),
                display: Display::None,
                ..default()
            },
            BackgroundColor(pal::PANEL),
        ))
        .with_children(super::cache_settings::build);
}

fn build_sidebar(body: &mut ChildSpawnerCommands) {
    body.spawn((
        Node {
            width: px(170),
            min_width: px(140),
            padding: UiRect::axes(px(16), px(20)),
            flex_direction: FlexDirection::Column,
            row_gap: px(4),
            ..default()
        },
        BackgroundColor(pal::PANEL_DEEP),
    ))
    .with_children(|side| {
        side.spawn(Node {
            margin: UiRect::bottom(px(10)),
            ..default()
        })
        .with_children(|c| {
            c.spawn(text_small("Key bindings", pal::AMBER, 16.));
        });
        side.spawn(Node {
            margin: UiRect::bottom(px(14)),
            max_width: percent(95),
            ..default()
        })
        .with_children(|c| {
            c.spawn(text_small(
                "Click a key to change it. Add a second binding with +.",
                pal::TEXT_MUTED,
                11.,
            ));
        });
        for cat in Category::ALL {
            side.spawn((
                CategoryTab(cat),
                Button,
                Node {
                    padding: UiRect::axes(px(12), px(10)),
                    ..default()
                },
                BackgroundColor(pal::PANEL_DEEP),
            ))
            .with_children(|c| {
                c.spawn((
                    CategoryTabLabel,
                    Text::new(cat.label()),
                    TextFont {
                        font_size: FontSize::Px(14.),
                        ..default()
                    },
                    TextColor(pal::TEXT_MUTED),
                ));
            });
        }
    });
}

fn build_middle(body: &mut ChildSpawnerCommands) {
    body.spawn((
        Node {
            flex_grow: 1.,
            min_width: px(360),
            padding: UiRect::axes(px(22), px(18)),
            flex_direction: FlexDirection::Column,
            row_gap: px(6),
            ..default()
        },
        BackgroundColor(pal::PANEL),
    ))
    .with_children(|mid| {
        // Column headers.
        mid.spawn(Node {
            padding: UiRect::axes(px(8), px(4)),
            column_gap: px(8),
            ..default()
        })
        .with_children(|head| {
            head.spawn(Node {
                flex_grow: 1.,
                ..default()
            })
            .with_children(|c| {
                c.spawn(text_small("ACTION", pal::TEXT_FAINT, 11.));
            });
            head.spawn(Node {
                width: px(84),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|c| {
                c.spawn(text_small("PRIMARY", pal::TEXT_FAINT, 11.));
            });
            head.spawn(Node {
                width: px(84),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|c| {
                c.spawn(text_small("ALT", pal::TEXT_FAINT, 11.));
            });
        });
        for cat in Category::ALL {
            mid.spawn((
                CategoryGroup(cat),
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(2),
                    display: if cat == Category::Movement {
                        Display::Flex
                    } else {
                        Display::None
                    },
                    ..default()
                },
            ))
            .with_children(|group| {
                if cat == Category::Weapons {
                    build_action_row(group, Target::Aim, 0);
                }
                for (row_pos, i) in ACTIONS
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.category == cat)
                    .map(|(i, _)| i)
                    .enumerate()
                {
                    build_action_row(group, Target::Key(i), row_pos);
                }
            });
        }
        mid.spawn((
            StatusLabel,
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(12.),
                ..default()
            },
            TextColor(pal::AMBER_SOFT),
            Node {
                margin: UiRect::top(px(14)),
                ..default()
            },
        ));
        mid.spawn((
            CaptureBanner,
            Node {
                margin: UiRect::top(px(6)),
                padding: UiRect::axes(px(10), px(6)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(pal::ROW_SELECTED),
        ))
        .with_children(|c| {
            c.spawn((CaptureHint, text_small("", pal::AMBER, 12.)));
        });
    });
}

fn build_action_row(group: &mut ChildSpawnerCommands, target: Target, row_pos: usize) {
    let bg = if row_pos.is_multiple_of(2) {
        pal::ROW
    } else {
        pal::ROW_ALT
    };
    group
        .spawn((
            RowButton(target),
            Button,
            Node {
                padding: UiRect::axes(px(8), px(7)),
                align_items: AlignItems::Center,
                column_gap: px(8),
                ..default()
            },
            BackgroundColor(bg),
        ))
        .with_children(|row| {
            row.spawn((
                RowLabel(target),
                Text::new(target.name()),
                TextFont {
                    font_size: FontSize::Px(13.),
                    ..default()
                },
                TextColor(pal::TEXT),
                Node {
                    flex_grow: 1.,
                    ..default()
                },
            ));
            if target == Target::Aim {
                row.spawn((
                    AimModeButton,
                    Button,
                    Node {
                        width: px(62),
                        height: px(28),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(pal::KEY_BG),
                ))
                .with_child((AimModeLabel, text_small("Hold", pal::TEXT, 12.)));
            }
            spawn_slot(row, target, Slot::Primary);
            spawn_slot(row, target, Slot::Alt);
        });
}

fn spawn_slot(row: &mut ChildSpawnerCommands, target: Target, slot: Slot) {
    row.spawn((
        SlotButton { target, slot },
        Button,
        Node {
            width: px(84),
            height: px(28),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            padding: UiRect::all(px(1)),
            ..default()
        },
        BackgroundColor(pal::KEY_BORDER),
    ))
    .with_children(|slot_border| {
        slot_border
            .spawn((
                Node {
                    width: percent(100),
                    height: percent(100),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(pal::KEY_BG),
            ))
            .with_children(|inner| {
                inner.spawn((
                    SlotLabel { target, slot },
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(13.),
                        ..default()
                    },
                    TextColor(pal::TEXT),
                ));
            });
    });
}

fn build_details(body: &mut ChildSpawnerCommands) {
    body.spawn((
        Node {
            width: px(260),
            min_width: px(220),
            padding: UiRect::axes(px(18), px(18)),
            flex_direction: FlexDirection::Column,
            row_gap: px(10),
            ..default()
        },
        BackgroundColor(pal::PANEL_DEEP),
    ))
    .with_children(|side| {
        side.spawn(text_small("SELECTED ACTION", pal::TEXT_FAINT, 11.));
        side.spawn((
            DetailTitle,
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(17.),
                ..default()
            },
            TextColor(pal::AMBER),
        ));
        side.spawn((
            DetailDescription,
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(12.),
                ..default()
            },
            TextColor(pal::TEXT_MUTED),
            Node {
                max_width: percent(100),
                margin: UiRect::bottom(px(6)),
                ..default()
            },
        ));
        build_diagram(side);
        build_sensitivity(side);
        build_invert(side);
        if RAW_MOUSE {
            build_mouse_toggle(side, "Raw mouse input", MouseToggle::Raw);
            build_raw_note(side);
        }
        build_mouse_toggle(side, "Scroll to switch weapons", MouseToggle::Scroll);
        build_mouse_toggle(side, "Killcam in demos and replays", MouseToggle::Killcam);
        build_audio(side);
    });
}

fn build_diagram(side: &mut ChildSpawnerCommands) {
    side.spawn(Node {
        width: percent(100),
        height: px(96),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        margin: UiRect::vertical(px(6)),
        ..default()
    })
    .with_children(|frame| {
        // Peek line-art diagram: hidden unless a peek action is selected.
        frame
            .spawn((
                DetailPeek,
                Node {
                    width: px(126),
                    height: px(74),
                    display: Display::None,
                    ..default()
                },
            ))
            .with_children(|p| {
                // Wall (vertical bar).
                p.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        right: px(10),
                        top: px(4),
                        width: px(3),
                        height: px(66),
                        ..default()
                    },
                    BackgroundColor(pal::AMBER_DIM),
                ));
                // Wall top cap.
                p.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        right: px(0),
                        top: px(4),
                        width: px(26),
                        height: px(3),
                        ..default()
                    },
                    BackgroundColor(pal::AMBER_DIM),
                ));
                // Figure head.
                p.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(32),
                        top: px(28),
                        width: px(10),
                        height: px(10),
                        ..default()
                    },
                    BackgroundColor(pal::AMBER),
                ));
                // Figure body (lean toward the wall).
                p.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(34),
                        top: px(40),
                        width: px(6),
                        height: px(22),
                        ..default()
                    },
                    BackgroundColor(pal::AMBER_SOFT),
                ));
                // Sight-line past the wall edge.
                p.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(42),
                        top: px(32),
                        width: px(66),
                        height: px(2),
                        ..default()
                    },
                    BackgroundColor(pal::AMBER_DIM),
                ));
            });
        // "Key cap" chip showing the primary binding for the selected action.
        frame
            .spawn((
                Node {
                    width: px(70),
                    height: px(70),
                    padding: UiRect::all(px(2)),
                    position_type: PositionType::Absolute,
                    ..default()
                },
                BackgroundColor(pal::AMBER_DIM),
            ))
            .with_children(|border| {
                border
                    .spawn((
                        Node {
                            width: percent(100),
                            height: percent(100),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(pal::PANEL_DEEP),
                    ))
                    .with_children(|inner| {
                        inner.spawn((
                            DetailKeyChip,
                            Text::new(""),
                            TextFont {
                                font_size: FontSize::Px(18.),
                                ..default()
                            },
                            TextColor(pal::AMBER),
                        ));
                    });
            });
    });
}

fn build_sensitivity(side: &mut ChildSpawnerCommands) {
    let markers = (SensValue, SensFill, SensMinus, SensPlus);
    build_slider(
        side,
        Slider::Sensitivity,
        "Mouse sensitivity",
        "1.00",
        markers,
    );
}

fn build_audio(side: &mut ChildSpawnerCommands) {
    side.spawn((
        text_small("AUDIO", pal::TEXT_FAINT, 11.),
        Node {
            margin: UiRect::top(px(14)),
            ..default()
        },
    ));
    let markers = (VolumeValue, VolumeFill, VolumeMinus, VolumePlus);
    build_slider(side, Slider::Volume, "Master volume", "100%", markers);
}

#[derive(Component, Clone, Copy, PartialEq)]
enum Slider {
    Sensitivity,
    Volume,
}

/// A labelled value with a `-` button, a fill bar and a `+` button.
fn build_slider<V: Component, F: Component, M: Component, P: Component>(
    side: &mut ChildSpawnerCommands,
    kind: Slider,
    label: &str,
    initial: &str,
    (value, fill, minus, plus): (V, F, M, P),
) {
    side.spawn(Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(4),
        margin: UiRect::top(px(10)),
        ..default()
    })
    .with_children(|col| {
        col.spawn(Node {
            column_gap: px(8),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|head| {
            head.spawn(Node {
                flex_grow: 1.,
                ..default()
            })
            .with_children(|c| {
                c.spawn(text_small(label, pal::TEXT, 12.));
            });
            head.spawn((
                value,
                Text::new(initial),
                TextFont {
                    font_size: FontSize::Px(13.),
                    ..default()
                },
                TextColor(pal::AMBER),
            ));
        });
        // Slider: - button, fill bar, + button.
        col.spawn(Node {
            column_gap: px(6),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|slider| {
            slider
                .spawn((
                    minus,
                    Button,
                    Node {
                        width: px(22),
                        height: px(22),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(pal::KEY_BG),
                ))
                .with_children(|c| {
                    c.spawn(text_small("-", pal::AMBER, 15.));
                });
            // Match the buttons' hit height while keeping the rail narrow.
            slider
                .spawn((
                    kind,
                    Button,
                    bevy::ui::RelativeCursorPosition::default(),
                    Node {
                        flex_grow: 1.,
                        height: px(22),
                        align_items: AlignItems::Center,
                        ..default()
                    },
                ))
                .with_children(|hit| {
                    hit.spawn((
                        Node {
                            width: percent(100),
                            height: px(6),
                            ..default()
                        },
                        bevy::ui::FocusPolicy::Pass,
                        BackgroundColor(pal::KEY_BG),
                    ))
                    .with_children(|track| {
                        track
                            .spawn((
                                fill,
                                Node {
                                    width: percent(25.),
                                    height: percent(100),
                                    ..default()
                                },
                                bevy::ui::FocusPolicy::Pass,
                                BackgroundColor(pal::AMBER),
                            ))
                            .with_child((
                                Node {
                                    position_type: PositionType::Absolute,
                                    right: px(-4),
                                    top: px(-5),
                                    width: px(8),
                                    height: px(16),
                                    ..default()
                                },
                                bevy::ui::FocusPolicy::Pass,
                                BackgroundColor(pal::AMBER),
                            ));
                    });
                });
            slider
                .spawn((
                    plus,
                    Button,
                    Node {
                        width: px(22),
                        height: px(22),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(pal::KEY_BG),
                ))
                .with_children(|c| {
                    c.spawn(text_small("+", pal::AMBER, 15.));
                });
        });
    });
}

fn build_invert(side: &mut ChildSpawnerCommands) {
    side.spawn(Node {
        column_gap: px(8),
        align_items: AlignItems::Center,
        margin: UiRect::top(px(10)),
        ..default()
    })
    .with_children(|row| {
        row.spawn(Node {
            flex_grow: 1.,
            ..default()
        })
        .with_children(|c| {
            c.spawn(text_small("Invert vertical axis", pal::TEXT, 12.));
        });
        row.spawn((
            InvertButton,
            Button,
            Node {
                padding: UiRect::axes(px(10), px(4)),
                ..default()
            },
            BackgroundColor(pal::KEY_BG),
        ))
        .with_children(|c| {
            c.spawn((
                InvertLabel,
                Text::new("Off"),
                TextFont {
                    font_size: FontSize::Px(12.),
                    ..default()
                },
                TextColor(pal::TEXT),
            ));
        });
    });
}

fn build_mouse_toggle(side: &mut ChildSpawnerCommands, label: &'static str, toggle: MouseToggle) {
    side.spawn(Node {
        column_gap: px(8),
        align_items: AlignItems::Center,
        margin: UiRect::top(px(10)),
        ..default()
    })
    .with_children(|row| {
        row.spawn(Node {
            flex_grow: 1.,
            ..default()
        })
        .with_children(|c| {
            c.spawn(text_small(label, pal::TEXT, 12.));
        });
        row.spawn((
            toggle,
            Button,
            Node {
                padding: UiRect::axes(px(10), px(4)),
                ..default()
            },
            BackgroundColor(pal::KEY_BG),
        ))
        .with_children(|c| {
            c.spawn((
                MouseToggleLabel(toggle),
                Text::new("On"),
                TextFont {
                    font_size: FontSize::Px(12.),
                    ..default()
                },
                TextColor(pal::TEXT),
            ));
        });
    });
}
fn build_raw_note(side: &mut ChildSpawnerCommands) {
    side.spawn((
        RawMouseNote,
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(11.),
            ..default()
        },
        TextColor(pal::TEXT_MUTED),
        Node {
            max_width: percent(100),
            margin: UiRect::top(px(4)),
            ..default()
        },
    ));
}

/// Why raw mouse input is not in use although it is switched on.
fn raw_mouse_note(on: bool) -> &'static str {
    #[cfg(target_os = "macos")]
    if on {
        use super::raw_mouse::{Status, status};
        match status() {
            Status::Denied => {
                return "Using accelerated input. Add First Contact to \
                        System Settings > Privacy & Security > Input Monitoring, then \
                        restart the game for raw mouse input.";
            }
            Status::Failed => {
                return "Raw mouse input could not start, so the system's accelerated \
                        movement is used.";
            }
            _ => {}
        }
    }
    let _ = on;
    ""
}

fn build_footer(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((
            Node {
                width: percent(100),
                padding: UiRect::axes(px(20), px(14)),
                align_items: AlignItems::Center,
                column_gap: px(10),
                ..default()
            },
            BackgroundColor(pal::PANEL_HEADER),
        ))
        .with_children(|footer| {
            footer
                .spawn((
                    DefaultsBtn,
                    Button,
                    Node {
                        padding: UiRect::axes(px(14), px(8)),
                        ..default()
                    },
                    BackgroundColor(pal::PANEL_DEEP),
                ))
                .with_children(|c| {
                    c.spawn(text_small("[ DEFAULTS ]", pal::AMBER_SOFT, 12.));
                });
            footer.spawn(Node {
                flex_grow: 1.,
                ..default()
            });
            footer.spawn(text_small("ESC", pal::TEXT_FAINT, 11.));
            footer
                .spawn((
                    CancelBtn,
                    Button,
                    Node {
                        padding: UiRect::axes(px(16), px(9)),
                        ..default()
                    },
                    BackgroundColor(pal::PANEL_DEEP),
                ))
                .with_children(|c| {
                    c.spawn(text_small("CANCEL", pal::TEXT, 12.));
                });
            footer
                .spawn((
                    ApplyBtn,
                    Button,
                    Node {
                        padding: UiRect::axes(px(20), px(9)),
                        ..default()
                    },
                    BackgroundColor(pal::APPLY_DISABLED),
                ))
                .with_children(|c| {
                    c.spawn(text_small("APPLY", Color::BLACK, 12.));
                });
        });
}

// ---------------------------------------------------------------------------
// PreUpdate: read interactions, capture keys, mirror draft state into the HUD.
// Runs *before* the gameplay input system; the client blocks gameplay input
// while `settings.open` is true.
// ---------------------------------------------------------------------------

type PointerTuple<'a> = (
    PointerState,
    Option<&'a SlotButton>,
    Option<&'a RowButton>,
    Option<&'a CategoryTab>,
    Option<&'a DefaultsBtn>,
    (Entity, Option<&'a CancelBtn>, Option<&'a ApplyBtn>),
    Option<&'a SensMinus>,
    Option<&'a SensPlus>,
    // Nested: a query tuple holds at most 15 items.
    (Option<&'a InvertButton>, Option<&'a MouseToggle>),
    Option<&'a VolumeMinus>,
    Option<&'a VolumePlus>,
    Option<&'a AimModeButton>,
    Option<&'a TabButton>,
    Option<&'a PresetButton>,
);

type TextTuple<'a> = (
    Mut<'a, Text>,
    Option<&'a SlotLabel>,
    Option<&'a RowLabel>,
    Option<&'a CategoryTabLabel>,
    Option<&'a DetailTitle>,
    Option<&'a DetailDescription>,
    Option<&'a DetailKeyChip>,
    Option<&'a SensValue>,
    Option<&'a InvertLabel>,
    Option<&'a MouseToggleLabel>,
    Option<&'a RawMouseNote>,
    Option<&'a StatusLabel>,
    Option<&'a VolumeValue>,
    Option<&'a AimModeLabel>,
    Option<&'a CaptureHint>,
);

type BgTuple<'a> = (
    Mut<'a, BackgroundColor>,
    Option<&'a SlotButton>,
    Option<&'a RowButton>,
    Option<&'a CategoryTab>,
    Option<&'a ApplyBtn>,
    Option<&'a TabButton>,
    Option<&'a PresetButton>,
);

type NodeTuple<'a> = (
    Mut<'a, Node>,
    Option<&'a Root>,
    Option<&'a CategoryGroup>,
    Option<&'a CaptureBanner>,
    Option<&'a SensFill>,
    Option<&'a DetailPeek>,
    Option<&'a VolumeFill>,
    Option<&'a TabPanel>,
);

pub(super) fn install(app: &mut App) {
    write_text_if_missing();
    app.add_systems(
        PreUpdate,
        (
            menu.after(super::browser::browse).before(super::input),
            super::cache_settings::update.after(menu),
            dynamic_controls.after(menu),
            occlusion_controls.after(menu),
            shafts_controls.after(menu),
            max_fps_controls.after(menu),
            agent_controls.after(menu),
        ),
    );
}

/// Picks the frame rate cap in the draft and marks it; Apply saves it.
fn max_fps_controls(
    mut s: ResMut<Settings>,
    mut buttons: Query<(Has<Pressed>, &MaxFpsButton, &mut BackgroundColor)>,
) {
    if !s.open {
        return;
    }
    for (pressed, MaxFpsButton(cap), _) in &buttons {
        if pressed {
            s.draft_max_fps = *cap;
        }
    }
    for (_, MaxFpsButton(cap), mut bg) in &mut buttons {
        let col = if *cap == s.draft_max_fps {
            pal::ROW_SELECTED
        } else {
            pal::ROW
        };
        if bg.0 != col {
            bg.0 = col;
        }
    }
}

/// Cycles light shafts through Auto, High, Low and Off in the draft and
/// shows what Auto means for the drafted preset; Apply saves it.
fn shafts_controls(
    mut s: ResMut<Settings>,
    buttons: Query<(), (Added<Pressed>, With<ShaftsButton>)>,
    mut labels: Query<&mut Text, With<ShaftsLabel>>,
) {
    if !s.open {
        return;
    }
    if !buttons.is_empty() {
        s.draft_light_shafts = s.draft_light_shafts.next();
    }
    let label = match s.draft_light_shafts {
        Shafts::Auto => match s.draft_graphics {
            Detail::High => "Light shafts: Auto (high)",
            Detail::Balanced | Detail::Performance => "Light shafts: Auto (off)",
        },
        Shafts::High => "Light shafts: High",
        Shafts::Low => "Light shafts: Low",
        Shafts::Off => "Light shafts: Off",
    };
    for mut text in &mut labels {
        if text.0 != label {
            text.0 = label.into();
        }
    }
}

/// Cycles ambient occlusion through Auto, On and Off in the draft and shows
/// what Auto means for the drafted preset; Apply saves it.
fn occlusion_controls(
    mut s: ResMut<Settings>,
    buttons: Query<(), (Added<Pressed>, With<OcclusionButton>)>,
    mut labels: Query<&mut Text, With<OcclusionLabel>>,
) {
    if !s.open {
        return;
    }
    if !buttons.is_empty() {
        s.draft_ambient_occlusion = s.draft_ambient_occlusion.next();
    }
    let label = match s.draft_ambient_occlusion {
        Occlusion::Auto if Occlusion::Auto.enabled(s.draft_graphics) => {
            "Ambient occlusion: Auto (on)"
        }
        Occlusion::Auto => "Ambient occlusion: Auto (off)",
        Occlusion::On => "Ambient occlusion: On",
        Occlusion::Off => "Ambient occlusion: Off",
    };
    for mut text in &mut labels {
        if text.0 != label {
            text.0 = label.into();
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn menu(
    mut commands: Commands,
    mut s: ResMut<Settings>,
    mut detail: ResMut<Detail>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    time: Res<Time<Real>>,
    sliders: Query<(&Slider, Has<Pressed>, &bevy::ui::RelativeCursorPosition)>,
    mut dragging: Local<Option<Slider>>,
    interactions: Query<PointerTuple>,
    mut texts: Query<TextTuple>,
    mut bgs: Query<BgTuple>,
    mut nodes: Query<NodeTuple>,
) {
    s.elapsed += time.delta_secs();

    // Always reflect `open` on the overlay even when closed so the UI is
    // consistent on the very first frame.
    for (mut node, root, group, banner, _, _, _, panel) in nodes.iter_mut() {
        if root.is_some() {
            node.display = if s.open { Display::Flex } else { Display::None };
        } else if let Some(TabPanel(tab)) = panel {
            node.display = if s.open && *tab == s.tab {
                Display::Flex
            } else {
                Display::None
            };
        } else if let Some(CategoryGroup(cat)) = group {
            node.display = if s.open && *cat == s.category {
                Display::Flex
            } else {
                Display::None
            };
        } else if banner.is_some() {
            node.display = if s.open && s.capturing.is_some() {
                Display::Flex
            } else {
                Display::None
            };
        }
    }

    let can_drag = s.open && s.tab == Tab::Controls && s.capturing.is_none();
    if !can_drag || !mouse.pressed(MouseButton::Left) {
        *dragging = None;
    } else {
        if mouse.just_pressed(MouseButton::Left) {
            *dragging = sliders
                .iter()
                .find(|(_, pressed, _)| *pressed)
                .map(|(kind, _, _)| *kind);
        }
        // Capture the original track until release, even over another control.
        for (kind, _, cursor) in &sliders {
            if Some(*kind) == *dragging
                && let Some(p) = cursor.normalized
            {
                let fraction = (p.x + 0.5).clamp(0., 1.);
                match kind {
                    Slider::Volume => s.draft_volume = (fraction * 100.).round() / 100.,
                    Slider::Sensitivity => {
                        s.draft_sensitivity = ((0.1 + fraction * 3.9) * 100.).round() / 100.
                    }
                }
            }
        }
    }

    if !s.open {
        s.capturing = None;
        return;
    }

    // Capture mouse buttons only for ADS, and consume that click so the
    // same input cannot also activate another settings control.
    let mut consumed_mouse = false;
    if let Some((target, slot)) = s.capturing {
        if keys.just_pressed(KeyCode::Escape) {
            s.capturing = None;
            s.set_status("Capture cancelled.");
        } else {
            let key = keys
                .get_just_pressed()
                .copied()
                .find(|k| !reserved(*k) && allowed_keys().contains(k));
            let input = key.map(AimInput::Key).or_else(|| {
                if target == Target::Aim {
                    mouse
                        .get_just_pressed()
                        .copied()
                        .next()
                        .map(AimInput::Mouse)
                } else {
                    None
                }
            });
            if let Some(input) = input {
                consumed_mouse = matches!(input, AimInput::Mouse(_));
                let result = match (target, input) {
                    (Target::Aim, input) => s.assign_aim(slot, input),
                    (Target::Key(index), AimInput::Key(key)) => s.assign(index, slot, key),
                    _ => unreachable!(),
                };
                s.capturing = None;
                match result {
                    Ok(()) if s.status.is_empty() => {
                        s.set_status(format!("Bound to {}.", input.label()))
                    }
                    Ok(()) => {}
                    Err(err) => s.set_status(err),
                }
            }
        }
    } else if keys.just_pressed(KeyCode::Escape) {
        s.leave();
        return;
    } else if s.tab == Tab::Controls && keys.just_pressed(KeyCode::Tab) {
        let i = Category::ALL.iter().position(|c| *c == s.category).unwrap();
        let next = Category::ALL[(i + 1) % Category::ALL.len()];
        s.category = next;
        let first = s.category_actions(next).next();
        if let Some(first) = first {
            s.selected = Target::Key(first);
        }
    }

    // --- 2. Interaction dispatch (left-click / hover) ------------------------
    let right_just_pressed = !consumed_mouse && mouse.just_pressed(MouseButton::Right);
    let mut next_capture: Option<(Target, Slot)> = s.capturing;
    let mut requested_category: Option<Category> = None;
    let mut requested_tab = None;
    let mut requested_preset = None;
    let mut requested_select: Option<Target> = None;
    let mut action = Action::None;
    let mut right_click_target: Option<(Target, Slot)> = None;
    for (
        interaction,
        slot,
        row,
        tab,
        def,
        (entity, cancel, apply),
        dec,
        inc,
        (invert, toggle),
        quieter,
        louder,
        aim_mode,
        tab_button,
        preset,
    ) in interactions.iter()
    {
        let pressed =
            !consumed_mouse && interaction.just_pressed() && mouse.just_pressed(MouseButton::Left);
        let hovered_or_pressed = interaction.engaged();
        if let Some(sb) = slot {
            if hovered_or_pressed && right_just_pressed {
                right_click_target = Some((sb.target, sb.slot));
            }
            if pressed && next_capture != Some((sb.target, sb.slot)) {
                next_capture = Some((sb.target, sb.slot));
                requested_select = Some(sb.target);
            }
        }
        if let Some(RowButton(i)) = row
            && pressed
        {
            requested_select = Some(*i);
        }
        if let Some(CategoryTab(cat)) = tab
            && pressed
        {
            requested_category = Some(*cat);
        }
        if def.is_some() && pressed {
            action = Action::Defaults;
        }
        if pressed && (cancel.is_some() || apply.is_some()) {
            // Closing hides the button before Bevy can deliver its pointer release.
            // Re-arm it so it can be clicked again when settings reopen.
            commands.entity(entity).remove::<Pressed>();
            action = if cancel.is_some() {
                Action::Cancel
            } else {
                Action::Apply
            };
        }
        if dec.is_some() && pressed {
            action = Action::Sensitivity(-0.05);
        }
        if inc.is_some() && pressed {
            action = Action::Sensitivity(0.05);
        }
        if invert.is_some() && pressed {
            action = Action::ToggleInvert;
        }
        if let Some(toggle) = toggle
            && pressed
        {
            action = match toggle {
                MouseToggle::Raw => Action::ToggleRawMouse,
                MouseToggle::Scroll => Action::ToggleScroll,
                MouseToggle::Killcam => Action::ToggleKillcam,
            };
        }
        if quieter.is_some() && pressed {
            action = Action::Volume(-VOLUME_STEP);
        }
        if louder.is_some() && pressed {
            action = Action::Volume(VOLUME_STEP);
        }
        if aim_mode.is_some() && pressed {
            requested_select = Some(Target::Aim);
            action = Action::ToggleAimMode;
        }
        if let Some(TabButton(tab)) = tab_button.filter(|_| pressed) {
            requested_tab = Some(*tab);
        }
        if let Some(PresetButton(preset)) = preset.filter(|_| pressed) {
            requested_preset = Some(*preset);
        }
    }
    s.capturing = next_capture;
    if let Some(tab) = requested_tab {
        s.tab = tab;
        s.capturing = None;
    }
    if let Some(preset) = requested_preset {
        s.draft_graphics = preset;
    }
    if let Some(cat) = requested_category
        && cat != s.category
    {
        s.category = cat;
        let first = s.category_actions(cat).next();
        if let Some(first) = first {
            s.selected = Target::Key(first);
        }
        s.capturing = None;
    }
    if let Some(i) = requested_select {
        s.selected = i;
    }
    if let Some((target, slot)) = right_click_target {
        match (target, slot) {
            (Target::Key(i), Slot::Alt) => s.clear_alt(i),
            (Target::Aim, Slot::Alt) => {
                s.draft_aim.alt = None;
                s.set_status("Alternate cleared.");
            }
            (_, Slot::Primary) => s.set_status("Primary cannot be empty."),
        }
    }

    // Apply pending action after loop (only one per frame wins, latest).
    static_dispatch(&mut s, action);
    if *detail != s.graphics {
        *detail = s.graphics;
    }

    // Clear transient status after a few seconds.
    if !s.status.is_empty() && s.elapsed - s.status_at > 4.0 {
        s.status.clear();
    }

    // --- 3. Mirror state into text labels -----------------------------------
    let selected_action = s.selected;
    let label = |target, slot| match (target, slot) {
        (Target::Aim, Slot::Primary) => s.draft_aim.primary.label(),
        (Target::Aim, Slot::Alt) => s
            .draft_aim
            .alt
            .map(AimInput::label)
            .unwrap_or_else(|| "+".into()),
        (Target::Key(i), Slot::Primary) => key_label(s.draft_bindings[i].primary),
        (Target::Key(i), Slot::Alt) => s.draft_bindings[i]
            .alt
            .map(key_label)
            .unwrap_or_else(|| "+".into()),
    };
    for (
        mut text,
        slot_label,
        row_label,
        tab_label,
        title,
        desc,
        chip,
        sens_val,
        invert_lbl,
        toggle_lbl,
        raw_note,
        status,
        volume,
        aim_mode,
        capture_hint,
    ) in texts.iter_mut()
    {
        if let Some(SlotLabel { target, slot }) = slot_label {
            text.0 = label(*target, *slot);
        }
        if let Some(RowLabel(target)) = row_label {
            text.0 = target.name().into();
        }
        if let Some(CategoryTabLabel) = tab_label {
            // handled via color below
        }
        if title.is_some() {
            text.0 = selected_action.name().into();
        }
        if desc.is_some() {
            text.0 = selected_action.detail().into();
        }
        if chip.is_some() {
            text.0 = label(selected_action, Slot::Primary);
        }
        if sens_val.is_some() {
            text.0 = format!("{:.2}", s.draft_sensitivity);
        }
        if invert_lbl.is_some() {
            text.0 = if s.draft_invert { "On" } else { "Off" }.into();
        }
        if let Some(label) = toggle_lbl {
            let enabled = match label.0 {
                MouseToggle::Raw => s.draft_raw_mouse,
                MouseToggle::Scroll => s.draft_scroll_weapons,
                MouseToggle::Killcam => s.draft_playback_killcam,
            };
            text.0 = if enabled { "On" } else { "Off" }.into();
        }
        if raw_note.is_some() {
            let note = raw_mouse_note(s.raw_mouse && s.draft_raw_mouse);
            if text.0 != note {
                text.0 = note.into();
            }
        }
        if status.is_some() {
            text.0 = s.status.clone();
        }
        if volume.is_some() {
            text.0 = volume_label(s.draft_volume);
        }
        if aim_mode.is_some() {
            text.0 = format!("{:?}", s.draft_aim.mode);
        }
        if capture_hint.is_some() {
            text.0 = if matches!(s.capturing, Some((Target::Aim, _))) {
                "Press a key or mouse button to assign. Esc to cancel."
            } else {
                "Press a key to assign. Esc to cancel. Right-click an alt slot to clear it."
            }
            .into();
        }
    }

    let selected_idx = s.selected;
    let draft_changed = s.draft_changed();

    // Marker-driven BackgroundColor updates.
    let capturing = s.capturing;
    let hovered_by = |ix: Target, sl: Slot| -> bool {
        interactions
            .iter()
            .any(|(i, s, ..)| s.is_some_and(|b| b.target == ix && b.slot == sl) && i.engaged())
    };
    let row_hovered = |ix: Target| -> bool {
        interactions
            .iter()
            .any(|(i, _, r, ..)| r.is_some_and(|RowButton(j)| *j == ix) && i.engaged())
    };
    let tab_hovered = |cat: Category| -> bool {
        interactions
            .iter()
            .any(|(i, _, _, t, ..)| t.is_some_and(|CategoryTab(c)| *c == cat) && i.engaged())
    };
    for (mut bg, slot, row, tab, apply, tab_button, preset) in bgs.iter_mut() {
        if let Some(SlotButton { target, slot: sl }) = slot {
            // The outer border (parent) is this entity; colour it to indicate
            // capture or hover.
            let col = if capturing == Some((*target, *sl)) {
                pal::AMBER
            } else if hovered_by(*target, *sl) {
                pal::AMBER_SOFT
            } else {
                pal::KEY_BORDER
            };
            *bg = BackgroundColor(col);
        }
        if let Some(RowButton(i)) = row {
            *bg = BackgroundColor(if *i == selected_idx {
                pal::ROW_SELECTED
            } else if row_hovered(*i) {
                pal::ROW_HOVER
            } else if matches!(i, Target::Aim) || matches!(i, Target::Key(index) if index % 2 == 0)
            {
                pal::ROW
            } else {
                pal::ROW_ALT
            });
        }
        if let Some(CategoryTab(cat)) = tab {
            *bg = BackgroundColor(if *cat == s.category {
                pal::ROW_SELECTED
            } else if tab_hovered(*cat) {
                pal::ROW_HOVER
            } else {
                pal::PANEL_DEEP
            });
        }
        if let Some(TabButton(tab)) = tab_button {
            *bg = BackgroundColor(if *tab == s.tab {
                pal::ROW_SELECTED
            } else {
                pal::PANEL_DEEP
            });
        }
        if let Some(PresetButton(preset)) = preset {
            *bg = BackgroundColor(if *preset == s.draft_graphics {
                pal::ROW_SELECTED
            } else {
                pal::ROW
            });
        }
        if apply.is_some() {
            *bg = BackgroundColor(if draft_changed {
                pal::AMBER
            } else {
                pal::APPLY_DISABLED
            });
        }
    }

    // Node-driven mutations (slider fill width, peek diagram visibility).
    let fill_frac = ((s.draft_sensitivity.clamp(0.1, 4.0) - 0.1) / 3.9) * 100.0;
    let peek_visible = matches!(selected_action.name(), "Peek left" | "Peek right");
    for (mut node, _root, _group, _banner, fill, peek, volume_fill, _) in nodes.iter_mut() {
        if fill.is_some() {
            node.width = percent(fill_frac);
        }
        if volume_fill.is_some() {
            node.width = percent(s.draft_volume * 100.);
        }
        if peek.is_some() {
            node.display = if peek_visible {
                Display::Flex
            } else {
                Display::None
            };
        }
    }
}

enum Action {
    None,
    Defaults,
    Cancel,
    Apply,
    Sensitivity(f32),
    ToggleInvert,
    ToggleRawMouse,
    ToggleScroll,
    ToggleKillcam,
    ToggleAimMode,
    Volume(f32),
}

const VOLUME_STEP: f32 = 0.05;

fn volume_label(volume: f32) -> String {
    if volume == 0. {
        "Muted".into()
    } else {
        format!("{:.0}%", volume * 100.)
    }
}

fn static_dispatch(s: &mut Settings, action: Action) {
    match action {
        Action::None => {}
        Action::Defaults => s.restore_defaults(),
        Action::Cancel => {
            s.cancel();
            s.open = false;
        }
        Action::Apply => {
            s.apply();
            s.open = false;
        }
        Action::Sensitivity(delta) => {
            s.draft_sensitivity = (s.draft_sensitivity + delta).clamp(0.1, 4.0);
        }
        Action::ToggleInvert => {
            s.draft_invert = !s.draft_invert;
        }
        Action::ToggleScroll => s.draft_scroll_weapons = !s.draft_scroll_weapons,
        Action::ToggleKillcam => s.draft_playback_killcam = !s.draft_playback_killcam,
        Action::ToggleRawMouse => {
            s.draft_raw_mouse = !s.draft_raw_mouse;
        }
        Action::ToggleAimMode => {
            s.draft_aim.mode = match s.draft_aim.mode {
                AimMode::Hold => AimMode::Toggle,
                AimMode::Toggle => AimMode::Hold,
            };
        }
        Action::Volume(delta) => {
            // Whole steps, so repeated presses land exactly on 0% and 100%.
            let steps = ((s.draft_volume + delta) / VOLUME_STEP).round();
            s.draft_volume = (steps * VOLUME_STEP).clamp(0., 1.);
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
impl Settings {
    pub(super) fn fresh() -> Self {
        let saved = SavedConfig {
            sensitivity: 1.0,
            invert: false,
            volume: 1.0,
            bindings: Default::default(),
            aim: AimBinding::default(),
            graphics: Detail::default(),
            map_cache: None,
            record_matches: false,
            playback_killcam: false,
            replay_iff: default_replay_iff(),
            fullscreen: true,
            anti_aliasing: AntiAliasing::Msaa,
            dynamic: Dynamic::default(),
            pcss: false,
            occlusion_culling: false,
            ambient_occlusion: Occlusion::Auto,
            light_shafts: Shafts::Auto,
            max_fps: None,
            raw_mouse: default_raw_mouse(),
            scroll_weapons: true,
            agent: AgentSettings::default(),
        };
        let bindings = bindings_from_saved(&saved);
        Self {
            open: false,
            sensitivity: 1.0,
            invert: false,
            raw_mouse: RAW_MOUSE,
            scroll_weapons: true,
            agent: AgentSettings::default(),
            volume: 1.0,
            draft_sensitivity: 1.0,
            draft_invert: false,
            draft_raw_mouse: RAW_MOUSE,
            draft_scroll_weapons: true,
            draft_playback_killcam: false,
            draft_agent: AgentSettings::default(),
            draft_volume: 1.0,
            draft_bindings: bindings.clone(),
            bindings,
            aim: saved.aim.validated(),
            draft_aim: saved.aim.validated(),
            graphics: saved.graphics,
            draft_graphics: saved.graphics,
            dynamic: saved.dynamic,
            draft_dynamic: saved.dynamic,
            ambient_occlusion: saved.ambient_occlusion,
            draft_ambient_occlusion: saved.ambient_occlusion,
            light_shafts: saved.light_shafts,
            draft_light_shafts: saved.light_shafts,
            max_fps: frame_cap::validated(saved.max_fps),
            draft_max_fps: frame_cap::validated(saved.max_fps),
            map_cache: None,
            record_matches: false,
            playback_killcam: false,
            replay_iff: default_replay_iff(),
            fullscreen: true,
            anti_aliasing: AntiAliasing::Msaa,
            pcss: false,
            occlusion_culling: false,
            tab: Tab::Controls,
            category: Category::Movement,
            selected: Target::Key(0),
            capturing: None,
            status: String::new(),
            status_at: -10.,
            elapsed: 0.,
        }
    }

    /// Applies an ambient occlusion choice without saving it.
    pub(super) fn set_ambient_occlusion(&mut self, choice: Occlusion) {
        self.ambient_occlusion = choice;
        self.draft_ambient_occlusion = choice;
    }

    pub(super) fn set_max_fps(&mut self, cap: Option<u16>) {
        self.max_fps = cap;
        self.draft_max_fps = cap;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(keys: &mut ButtonInput<KeyCode>, k: KeyCode) {
        keys.press(k);
    }

    #[test]
    fn pcss_defaults_off_and_round_trips() {
        assert!(!from_text("").pcss);
        assert!(!from_text("pcss = invalid").pcss);
        let on = from_text("pcss = true");
        assert!(on.pcss);
        assert!(from_text(&to_text(&on)).pcss);
    }

    #[test]
    fn occlusion_culling_defaults_off_and_round_trips() {
        assert!(!from_text("").occlusion_culling);
        assert!(!from_text("occlusion_culling = maybe\n").occlusion_culling);
        let on = from_text("occlusion_culling = true\n");
        assert!(on.occlusion_culling);
        let text = to_text(&on);
        assert!(text.contains("\nocclusion_culling = true\n"), "{text}");
        assert!(from_text(&text).occlusion_culling);
    }

    #[test]
    fn anti_aliasing_defaults_to_msaa_and_round_trips_taa() {
        assert_eq!(from_text("").anti_aliasing, AntiAliasing::Msaa);
        assert_eq!(
            from_text("anti_aliasing = bogus\n").anti_aliasing,
            AntiAliasing::Msaa
        );
        let taa = from_text("anti_aliasing = TAA\n");
        assert_eq!(taa.anti_aliasing, AntiAliasing::Taa);
        let text = to_text(&taa);
        assert!(text.contains("\nanti_aliasing = taa\n"), "{text}");
        assert_eq!(from_text(&text).anti_aliasing, AntiAliasing::Taa);
    }

    #[test]
    fn playback_killcam_defaults_off_and_round_trips() {
        assert!(!from_text("").playback_killcam);
        assert!(!from_text("playback_killcam = maybe").playback_killcam);
        let on = from_text("playback_killcam = true");
        assert!(on.playback_killcam && from_text(&to_text(&on)).playback_killcam);
        let mut s = Settings::fresh();
        static_dispatch(&mut s, Action::ToggleKillcam);
        assert!(s.draft_changed() && !s.playback_killcam());
        s.cancel();
        assert!(!s.draft_playback_killcam);
        static_dispatch(&mut s, Action::ToggleKillcam);
        s.restore_defaults();
        assert!(!s.draft_playback_killcam);
    }

    #[test]
    fn scroll_switch_defaults_on_and_round_trips() {
        assert!(from_text("").scroll_weapons);
        let mut s = Settings::fresh();
        static_dispatch(&mut s, Action::ToggleScroll);
        assert!(s.draft_changed());
        assert!(s.scroll_weapons);
        s.cancel();
        assert!(s.draft_scroll_weapons);
        let mut saved = from_text("");
        saved.scroll_weapons = false;
        assert!(!from_text(&to_text(&saved)).scroll_weapons);
        static_dispatch(&mut s, Action::ToggleScroll);
        s.restore_defaults();
        assert!(s.draft_scroll_weapons);
    }

    #[test]
    fn raw_mouse_input_defaults_on_for_macos_and_applies_like_any_setting() {
        assert_eq!(from_text("").raw_mouse, cfg!(target_os = "macos"));
        let mut s = Settings::fresh();
        assert_eq!(s.raw_mouse, RAW_MOUSE);
        static_dispatch(&mut s, Action::ToggleRawMouse);
        assert!(s.draft_changed());
        s.cancel();
        assert_eq!(s.draft_raw_mouse, RAW_MOUSE, "cancel keeps the old value");
        static_dispatch(&mut s, Action::ToggleRawMouse);
        s.restore_defaults();
        assert_eq!(s.draft_raw_mouse, RAW_MOUSE);
        if RAW_MOUSE {
            let off = SavedConfig {
                raw_mouse: false,
                ..saved_from(
                    1.0,
                    false,
                    1.0,
                    &default_bindings(),
                    AimBinding::default(),
                    Detail::High,
                )
            };
            let text = to_text(&off);
            assert!(text.contains("\nraw_mouse = false\n"), "{text}");
            assert!(!from_text(&text).raw_mouse);
        }
    }

    #[test]
    fn graphics_settings_default_and_preserve_existing_controls_and_audio() {
        let text = "sensitivity = 1.25\nvolume = 0.4\ninvert_mouse = true\n[keys]\nmove_forward = I\naim_down_sights = J\n";
        let old = from_text(text);
        assert_eq!(old.graphics, Detail::Balanced);
        for (line, expected) in [
            ("preset = high", Detail::High),
            ("preset = Balanced", Detail::Balanced),
            ("preset = PERFORMANCE", Detail::Performance),
            ("preset = bad", Detail::Balanced),
            // Before Balanced: High was the middle preset, Native the top.
            ("graphics = high", Detail::Balanced),
            ("graphics = Native", Detail::High),
            ("graphics = performance", Detail::Performance),
            ("preset = high\ngraphics = performance", Detail::High),
        ] {
            let saved = from_text(&format!("{line}\n{text}"));
            assert_eq!(saved.graphics, expected, "{line}");
            assert_eq!(saved.sensitivity, old.sensitivity);
            assert_eq!(saved.volume, old.volume);
            assert_eq!(saved.invert, old.invert);
            assert_eq!(bindings_from_saved(&saved), bindings_from_saved(&old));
            assert_eq!(saved.aim, old.aim);
            let written = to_text(&saved);
            assert!(!written.contains("\ngraphics ="), "{written}");
            assert_eq!(from_text(&written).graphics, expected);
            let json = serde_json::to_value(&saved).unwrap();
            assert_eq!(
                serde_json::from_value::<SavedConfig>(migrate_preset(json))
                    .unwrap()
                    .graphics,
                expected
            );
        }
        let json = |text: &str| {
            serde_json::from_value::<SavedConfig>(migrate_preset(
                serde_json::from_str(text).unwrap(),
            ))
            .unwrap()
        };
        assert_eq!(json(r#"{"graphics":"High"}"#).graphics, Detail::Balanced);
        assert_eq!(json(r#"{"graphics":"Native"}"#).graphics, Detail::High);
        assert_eq!(
            json(r#"{"graphics":"Native","preset":"Performance"}"#).graphics,
            Detail::Performance
        );
        let invalid = json(r#"{"graphics":"bogus","volume":0.4,"sensitivity":2.0}"#);
        assert_eq!(invalid.graphics, Detail::Balanced);
        assert_eq!(invalid.volume, 0.4);
        assert_eq!(invalid.sensitivity, 2.0);
    }

    fn open_controls() -> App {
        let mut settings = Settings::fresh();
        settings.open = true;
        let mut app = App::new();
        app.insert_resource(settings)
            .insert_resource(Detail::High)
            .insert_resource(Time::<Real>::default())
            .insert_resource(ButtonInput::<KeyCode>::default())
            .insert_resource(ButtonInput::<MouseButton>::default())
            .add_systems(Startup, setup)
            .add_systems(Update, menu);
        app.update();
        app
    }

    #[test]
    fn drag_stays_on_the_pressed_track_until_release() {
        let mut app = open_controls();
        let mut tracks = app.world_mut().query::<(Entity, &Slider)>();
        let mut track = |kind| {
            tracks
                .iter(app.world())
                .find(|(_, s)| **s == kind)
                .unwrap()
                .0
        };
        let volume = track(Slider::Volume);
        let sensitivity = track(Slider::Sensitivity);
        // The pointer over a track, holding it down or not.
        let point = |app: &mut App, id: Entity, x: f32, over: bool, pressed: bool| {
            let mut track = app.world_mut().entity_mut(id);
            track.insert((
                crate::client::hud_style::Hovered(over),
                bevy::ui::RelativeCursorPosition {
                    cursor_over: over,
                    normalized: Some(vec2(x, 0.)),
                },
            ));
            if pressed {
                track.insert(Pressed);
            } else {
                track.remove::<Pressed>();
            }
        };
        let left = MouseButton::Left;
        type Mouse = ButtonInput<MouseButton>;
        app.world_mut().resource_mut::<Mouse>().press(left);
        point(&mut app, volume, -0.23, true, true);
        app.update();
        assert_eq!(app.world().resource::<Settings>().volume(), 0.27);
        app.world_mut().resource_mut::<Mouse>().clear();
        point(&mut app, volume, 0.8, false, false);
        point(&mut app, sensitivity, 0.1, true, false);
        app.update();
        let s = app.world().resource::<Settings>();
        assert_eq!((s.draft_volume, s.draft_sensitivity), (1., 1.));
        app.world_mut().resource_mut::<Mouse>().release(left);
        point(&mut app, volume, -0.5, true, false);
        app.update();
        assert_eq!(app.world().resource::<Settings>().draft_volume, 1.);
        app.world_mut().resource_mut::<Mouse>().press(left);
        point(&mut app, sensitivity, -0.5, true, true);
        app.update();
        assert_eq!(app.world().resource::<Settings>().draft_sensitivity, 0.1);
        app.world_mut().resource_mut::<Mouse>().clear();
        point(&mut app, sensitivity, 0.6, false, false);
        app.update();
        assert_eq!(app.world().resource::<Settings>().draft_sensitivity, 4.);
    }

    #[test]
    fn agent_choices_are_drafts_and_survive_settings_round_trip() {
        let mut app = open_controls();
        app.add_systems(Update, agent_controls);
        app.world_mut().resource_mut::<Settings>().tab = Tab::Agent;
        let ids: Vec<_> = app
            .world_mut()
            .query::<(Entity, &AgentChoice)>()
            .iter(app.world())
            .filter(|(_, choice)| choice.1)
            .map(|(e, _)| e)
            .collect();
        assert_eq!(ids.len(), 3);
        for id in ids {
            app.world_mut().entity_mut(id).insert(Pressed);
        }
        app.update();
        let mut s = app.world_mut().resource_mut::<Settings>();
        assert!(s.draft_changed());
        assert_eq!(s.agent, AgentSettings::default());
        let chosen = s.draft_agent;
        assert!(chosen.claude && chosen.review && chosen.skip_preload);
        s.cancel();
        assert_eq!(s.draft_agent, s.agent);
        s.agent = chosen;
        assert_eq!(from_text(&to_text(&s.saved())).agent, chosen);
        assert_eq!(from_text("").agent, AgentSettings::default());
    }

    #[test]
    fn graphics_tab_selects_a_draft_and_cancel_and_defaults_restore_it() {
        let mut app = open_controls();
        let tab = app
            .world_mut()
            .query::<(Entity, &TabButton)>()
            .iter(app.world())
            .find(|(_, button)| button.0 == Tab::Graphics)
            .unwrap()
            .0;
        let preset = app
            .world_mut()
            .query::<(Entity, &PresetButton)>()
            .iter(app.world())
            .find(|(_, button)| button.0 == Detail::Performance)
            .unwrap()
            .0;
        let click = |app: &mut App, entity: Entity| {
            let world = app.world_mut();
            world.entity_mut(entity).insert(Pressed);
            world
                .resource_mut::<ButtonInput<MouseButton>>()
                .press(MouseButton::Left);
            app.update();
            let world = app.world_mut();
            world.entity_mut(entity).remove::<Pressed>();
            let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
            mouse.release(MouseButton::Left);
            mouse.clear();
        };
        // Cancel disappears on press. The release lands outside the hidden menu.
        let cancel = app
            .world_mut()
            .query_filtered::<Entity, With<CancelBtn>>()
            .single(app.world())
            .unwrap();
        app.world_mut().entity_mut(cancel).insert(Pressed);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert!(!app.world().resource::<Settings>().open);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .reset_all();
        app.update();
        app.world_mut().resource_mut::<Settings>().open = true;
        app.update();
        click(&mut app, tab);
        assert!(app.world().resource::<Settings>().open);
        assert!(app.world().get::<Pressed>(cancel).is_none());
        assert_eq!(app.world().resource::<Settings>().tab, Tab::Graphics);
        click(&mut app, preset);
        assert_eq!(
            app.world().resource::<Settings>().draft_graphics,
            Detail::Performance
        );
        assert_eq!(
            *app.world().resource::<Detail>(),
            Detail::Balanced,
            "draft is not applied"
        );
        let mut s = app.world_mut().resource_mut::<Settings>();
        assert!(s.draft_changed());
        s.cancel();
        assert_eq!(s.draft_graphics, Detail::Balanced);
        s.draft_graphics = Detail::Performance;
        s.restore_defaults();
        assert_eq!(s.draft_graphics, Detail::Balanced);
        let mut detail = Detail::Performance;
        detail.cycle();
        assert_eq!(detail, Detail::Balanced);
        detail.cycle();
        assert_eq!(detail, Detail::High);
        detail.cycle();
        assert_eq!(detail, Detail::Performance);
    }

    #[test]
    fn dynamic_resolution_round_trips_settings_cfg_and_follows_the_draft() {
        let defaults = from_text("volume = 0.5").dynamic;
        assert_eq!(defaults, Dynamic::default());
        let mut cfg = from_text("dynamic_resolution = 120\ndynamic_resolution_min = 60");
        assert_eq!((cfg.dynamic.fps, cfg.dynamic.floor), (Some(120), 60));
        let text = to_text(&cfg);
        assert!(text.contains("\ndynamic_resolution = 120\n"), "{text}");
        assert!(text.contains("\ndynamic_resolution_min = 60\n"), "{text}");
        assert_eq!(from_text(&text).dynamic, cfg.dynamic);
        cfg.dynamic = Dynamic::default();
        assert!(to_text(&cfg).contains("\ndynamic_resolution = off\n"));
        let odd = from_text("dynamic_resolution = 75\ndynamic_resolution_min = 3");
        assert_eq!(odd.dynamic, Dynamic::default(), "values it does not offer");

        let mut s = Settings::fresh();
        assert!(!s.draft_changed());
        s.draft_dynamic.next_target();
        assert!(s.draft_changed());
        assert_eq!(s.dynamic().fps, None, "the draft is not applied");
        s.cancel();
        assert_eq!(s.draft_dynamic, Dynamic::default());
        s.draft_dynamic.next_floor();
        s.restore_defaults();
        assert_eq!(s.draft_dynamic, Dynamic::default());
    }

    #[test]
    fn light_shafts_round_trip_settings_cfg_and_json() {
        assert_eq!(from_text("volume = 0.5").light_shafts, Shafts::Auto);
        for choice in [Shafts::Auto, Shafts::High, Shafts::Low, Shafts::Off] {
            let mut cfg = from_text("");
            cfg.light_shafts = choice;
            let text = to_text(&cfg);
            assert!(
                text.contains(&format!("\nlight_shafts = {}\n", choice.token())),
                "{text}"
            );
            assert_eq!(from_text(&text).light_shafts, choice);
            let saved = serde_json::to_string(&cfg).unwrap();
            let read: SavedConfig = serde_json::from_str(&saved).unwrap();
            assert_eq!(read.light_shafts, choice, "{saved}");
        }
        assert_eq!(from_text("light_shafts = LOW").light_shafts, Shafts::Low);
        assert_eq!(from_text("light_shafts = ultra").light_shafts, Shafts::Auto);
        let json = |text: &str| {
            serde_json::from_str::<SavedConfig>(text)
                .unwrap()
                .light_shafts
        };
        assert_eq!(json(r#"{"volume":0.4}"#), Shafts::Auto);
        assert_eq!(json(r#"{"light_shafts":"ultra"}"#), Shafts::Auto);
    }

    #[test]
    fn ambient_occlusion_round_trips_settings_cfg_and_follows_the_draft() {
        assert_eq!(from_text("volume = 0.5").ambient_occlusion, Occlusion::Auto);
        for choice in [Occlusion::Auto, Occlusion::On, Occlusion::Off] {
            let mut cfg = from_text("");
            cfg.ambient_occlusion = choice;
            let text = to_text(&cfg);
            assert!(
                text.contains(&format!("\nssao = {}\n", choice.token())),
                "{text}"
            );
            assert_eq!(from_text(&text).ambient_occlusion, choice);
        }
        assert_eq!(from_text("ssao = OFF").ambient_occlusion, Occlusion::Off);
        assert_eq!(from_text("ssao = maybe").ambient_occlusion, Occlusion::Auto);
        // Older files carry the old default `off` for everyone: it becomes
        // Auto, while an explicit `on` stays on and `ssao` wins over both.
        let legacy = |line: &str| from_text(line).ambient_occlusion;
        assert_eq!(legacy("ambient_occlusion = off"), Occlusion::Auto);
        assert_eq!(legacy("ambient_occlusion = on"), Occlusion::On);
        assert_eq!(legacy("ambient_occlusion = on\nssao = off"), Occlusion::Off);
        assert!(!to_text(&from_text("ambient_occlusion = on")).contains("ambient_occlusion ="));
        let json = |text: &str| {
            serde_json::from_str::<SavedConfig>(text)
                .unwrap()
                .ambient_occlusion
        };
        assert_eq!(json(r#"{"volume":0.4}"#), Occlusion::Auto);
        assert_eq!(json(r#"{"ambient_occlusion":false}"#), Occlusion::Auto);
        assert_eq!(json(r#"{"ambient_occlusion":true}"#), Occlusion::On);
        let mut cfg = from_text("");
        cfg.ambient_occlusion = Occlusion::Off;
        let saved = serde_json::to_string(&cfg).unwrap();
        assert_eq!(json(&saved), Occlusion::Off, "{saved}");

        let mut app = App::new();
        let mut settings = Settings::fresh();
        settings.open = true;
        app.insert_resource(settings)
            .add_systems(Update, occlusion_controls);
        let button = app.world_mut().spawn(OcclusionButton).id();
        let label = app.world_mut().spawn((OcclusionLabel, Text::new(""))).id();
        let text = |app: &App| app.world().get::<Text>(label).unwrap().0.clone();
        app.update();
        assert_eq!(text(&app), "Ambient occlusion: Auto (on)");
        app.world_mut().resource_mut::<Settings>().draft_graphics = Detail::Performance;
        app.update();
        assert_eq!(text(&app), "Ambient occlusion: Auto (off)");
        for want in [
            "Ambient occlusion: On",
            "Ambient occlusion: Off",
            "Ambient occlusion: Auto (off)",
        ] {
            app.world_mut().entity_mut(button).remove::<Pressed>();
            app.update();
            app.world_mut().entity_mut(button).insert(Pressed);
            app.update();
            assert_eq!(text(&app), want);
        }
        app.world_mut().entity_mut(button).remove::<Pressed>();
        app.update();
        app.world_mut().entity_mut(button).insert(Pressed);
        app.update();
        let mut s = app.world_mut().resource_mut::<Settings>();
        assert_eq!(s.draft_ambient_occlusion, Occlusion::On);
        assert!(s.draft_changed());
        assert_eq!(
            s.ambient_occlusion(),
            Occlusion::Auto,
            "the draft is not applied"
        );
        s.cancel();
        assert_eq!(s.draft_ambient_occlusion, Occlusion::Auto);
        s.draft_ambient_occlusion = Occlusion::Off;
        s.restore_defaults();
        assert_eq!(s.draft_ambient_occlusion, Occlusion::Auto);
    }

    #[test]
    fn max_fps_round_trips_settings_cfg_and_the_choice_list_picks_it() {
        assert_eq!(
            from_text("volume = 0.5").max_fps,
            None,
            "unlimited by default"
        );
        let mut cfg = from_text("max_fps = 144");
        assert_eq!(cfg.max_fps, Some(144));
        let text = to_text(&cfg);
        assert!(text.contains("\nmax_fps = 144\n"), "{text}");
        assert_eq!(from_text(&text).max_fps, Some(144));
        cfg.max_fps = None;
        assert!(to_text(&cfg).contains("\nmax_fps = unlimited\n"));
        assert_eq!(from_text("max_fps = 75").max_fps, None, "not on offer");
        let json: SavedConfig = serde_json::from_str(r#"{"volume":0.4}"#).unwrap();
        assert_eq!(json.max_fps, None, "older saves stay unlimited");
        let json: SavedConfig = serde_json::from_str(r#"{"max_fps":165}"#).unwrap();
        assert_eq!(json.max_fps, Some(165));

        let mut app = App::new();
        let mut settings = Settings::fresh();
        settings.open = true;
        app.insert_resource(settings)
            .add_systems(Update, max_fps_controls);
        let buttons: Vec<_> = frame_cap::CAPS
            .iter()
            .map(|cap| {
                app.world_mut()
                    .spawn((MaxFpsButton(*cap), BackgroundColor(pal::ROW)))
                    .id()
            })
            .collect();
        let selected = |app: &App| -> Vec<bool> {
            buttons
                .iter()
                .map(|b| app.world().get::<BackgroundColor>(*b).unwrap().0 == pal::ROW_SELECTED)
                .collect()
        };
        app.update();
        assert_eq!(
            selected(&app),
            [true, false, false, false, false, false, false, false]
        );
        assert_eq!(&frame_cap::CAPS[2..5], &[Some(60), Some(100), Some(120)]);
        app.world_mut().entity_mut(buttons[3]).insert(Pressed);
        app.update();
        assert_eq!(
            selected(&app),
            [false, false, false, true, false, false, false, false]
        );
        let mut s = app.world_mut().resource_mut::<Settings>();
        assert_eq!(s.draft_max_fps, Some(100));
        assert!(s.draft_changed());
        assert_eq!(s.max_fps(), None, "the draft is not applied");
        s.apply();
        assert_eq!(s.max_fps(), Some(100));
        assert_eq!(from_text(&to_text(&s.saved())).max_fps, Some(100));
        s.restore_defaults();
        assert_eq!(s.draft_max_fps, None);
        s.cancel();
        assert_eq!(s.draft_max_fps, Some(100));
    }

    #[test]
    fn the_map_cache_folder_survives_a_restart() {
        assert_eq!(from_text("volume = 0.5").map_cache, None);
        let mut cfg = from_text("volume = 0.5");
        cfg.map_cache = Some(PathBuf::from("/data/fc maps"));
        let text = to_text(&cfg);
        assert!(text.contains("\nmap_cache = /data/fc maps\n"), "{text}");
        assert_eq!(from_text(&text).map_cache, cfg.map_cache);
        let json = serde_json::to_string(&cfg).unwrap();
        assert_eq!(
            serde_json::from_str::<SavedConfig>(&json)
                .unwrap()
                .map_cache,
            cfg.map_cache
        );
        assert!(!to_text(&from_text("")).contains("map_cache"));
    }

    #[test]
    fn the_storage_tab_shows_the_folder_and_refuses_one_it_cannot_write() {
        let mut settings = Settings::fresh();
        settings.open = true;
        settings.tab = Tab::Storage;
        let mut app = App::new();
        app.insert_resource(settings)
            .insert_resource(Detail::High)
            .insert_resource(Time::<Real>::default())
            .insert_resource(ButtonInput::<KeyCode>::default())
            .insert_resource(ButtonInput::<MouseButton>::default())
            .add_message::<bevy::input::keyboard::KeyboardInput>()
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (menu, super::super::cache_settings::update.after(menu)),
            );
        app.update();
        let shown = app
            .world_mut()
            .query::<(&TabPanel, &Node)>()
            .iter(app.world())
            .find(|(panel, _)| panel.0 == Tab::Storage)
            .map(|(_, node)| node.display);
        assert_eq!(shown, Some(Display::Flex));
        let texts: Vec<String> = app
            .world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|t| t.0.clone())
            .collect();
        let expected = net::map_cache::location().map_or("In use: none".to_owned(), |(dir, _)| {
            format!("In use: {}", dir.display())
        });
        assert!(texts.contains(&expected), "{texts:?}");
        // A path below a file cannot be created; nothing changes.
        let file = std::env::temp_dir().join(format!("fc-cache-file-{}", std::process::id()));
        std::fs::write(&file, b"").unwrap();
        let mut s = app.world_mut().resource_mut::<Settings>();
        let before = net::map_cache::location();
        let refused = s.use_map_cache(Some(file.join("maps")));
        let _ = std::fs::remove_file(&file);
        assert!(refused.unwrap_err().starts_with("Cannot use"));
        assert_eq!(s.map_cache(), None);
        assert_eq!(net::map_cache::location(), before);
        let refused = s.use_map_cache(game_root().map(|root| root.join("assets/maps")));
        if game_root().is_some() {
            assert!(refused.unwrap_err().contains("assets"));
        }
    }

    #[test]
    fn replay_iff_starts_at_always_and_round_trips_independently_of_live_iff() {
        use net::Iff;
        let mut settings = Settings::fresh();
        assert_eq!(settings.replay_iff(), Iff::Names);
        assert_eq!(from_text("iff = Off").replay_iff, Iff::Names);
        assert_eq!(from_text("replay_iff = unexpected").replay_iff, Iff::Names);
        let old: SavedConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(old.replay_iff, Iff::Names);
        for mode in Iff::ALL {
            assert_eq!(settings.replay_iff(), mode);
            let text = to_text(&settings.saved());
            if mode == Iff::Names {
                assert!(text.contains("\nreplay_iff = Always\n"));
            }
            assert_eq!(from_text(&text).replay_iff, mode);
            settings.cycle_replay_iff();
        }
        assert_eq!(settings.replay_iff(), Iff::Names);
        assert_eq!(Iff::default(), Iff::LineOfSight);
    }

    #[test]
    fn legacy_iff_preferences_are_ignored() {
        let old = from_text("iff = Off\nvolume = 0.5");
        assert_eq!(old.volume, 0.5);
        assert!(!to_text(&old).lines().any(|line| line.starts_with("iff =")));
        let old: SavedConfig = serde_json::from_str(r#"{"iff":"Friendly","volume":0.5}"#).unwrap();
        assert_eq!(old.volume, 0.5);
        assert!(!serde_json::to_string(&old).unwrap().contains("\"iff\""));
    }

    #[test]
    fn aim_settings_round_trip_and_default_right_mouse_hold() {
        let old = serde_json::from_str::<SavedConfig>(r#"{"sensitivity":1.25}"#).unwrap();
        assert_eq!(old.aim, AimBinding::default());
        assert_eq!(
            from_text("[keys]\nmove_forward = W").aim,
            AimBinding::default()
        );
        let mut settings = Settings::fresh();
        settings
            .assign_aim(Slot::Primary, AimInput::Key(KeyCode::KeyJ))
            .unwrap();
        settings
            .assign_aim(Slot::Alt, AimInput::Mouse(MouseButton::Right))
            .unwrap();
        static_dispatch(&mut settings, Action::ToggleAimMode);
        assert!(settings.draft_changed());
        let saved = saved_from(
            1.,
            false,
            1.,
            &settings.draft_bindings,
            settings.draft_aim,
            settings.draft_graphics,
        );
        let text = to_text(&saved);
        assert!(text.contains("aim_down_sights = J, MouseRight"));
        assert!(text.contains("aim_down_sights_mode = Toggle"));
        assert_eq!(from_text(&text).aim, settings.draft_aim);
        let json = serde_json::to_string(&saved).unwrap();
        assert_eq!(
            serde_json::from_str::<SavedConfig>(&json).unwrap().aim,
            settings.draft_aim
        );
        settings.cancel();
        assert_eq!(settings.draft_aim, AimBinding::default());
        settings
            .assign_aim(Slot::Primary, AimInput::Mouse(MouseButton::Middle))
            .unwrap();
        settings.restore_defaults();
        assert_eq!(settings.draft_aim, AimBinding::default());
    }

    #[test]
    fn keyboard_only_ads_replaces_right_click_and_toggle_survives_release() {
        let mut settings = Settings::fresh();
        let mut aim = AimState::default();
        let mut keys = ButtonInput::<KeyCode>::default();
        let mut mouse = ButtonInput::<MouseButton>::default();
        mouse.press(MouseButton::Right);
        settings.update_aim(&mut aim, &keys, &mouse);
        assert!(aim.active);
        mouse.release(MouseButton::Right);
        settings.update_aim(&mut aim, &keys, &mouse);
        assert!(!aim.active);
        settings
            .assign_aim(Slot::Primary, AimInput::Key(KeyCode::KeyJ))
            .unwrap();
        settings.aim = settings.draft_aim;
        mouse.press(MouseButton::Right);
        settings.update_aim(&mut aim, &keys, &mouse);
        assert!(!aim.active, "right-click was replaced");
        keys.press(KeyCode::KeyJ);
        settings.update_aim(&mut aim, &keys, &mouse);
        assert!(aim.active);
        keys.release(KeyCode::KeyJ);
        settings.update_aim(&mut aim, &keys, &mouse);
        assert!(!aim.active);
        settings.aim.mode = AimMode::Toggle;
        keys.press(KeyCode::KeyJ);
        settings.update_aim(&mut aim, &keys, &mouse);
        assert!(aim.active);
        keys.clear_just_pressed(KeyCode::KeyJ);
        settings.update_aim(&mut aim, &keys, &mouse);
        assert!(aim.active);
        keys.release(KeyCode::KeyJ);
        settings.update_aim(&mut aim, &keys, &mouse);
        assert!(aim.active);
        keys.press(KeyCode::KeyJ);
        settings.update_aim(&mut aim, &keys, &mouse);
        assert!(!aim.active);
    }

    #[test]
    fn suppressed_aim_inputs_must_be_released_before_gameplay_resumes() {
        let mut settings = Settings::fresh();
        settings.aim.primary = AimInput::Key(KeyCode::KeyJ);
        settings.aim.alt = Some(AimInput::Mouse(MouseButton::Right));
        let mut keys = ButtonInput::<KeyCode>::default();
        let mut mouse = ButtonInput::<MouseButton>::default();
        for mode in [AimMode::Hold, AimMode::Toggle] {
            settings.aim.mode = mode;
            let mut aim = AimState::default();
            keys.press(KeyCode::KeyJ);
            aim.block(); // chat, feedback, menus, or loss of focus
            settings.update_aim(&mut aim, &keys, &mouse);
            assert!(!aim.active);
            keys.release(KeyCode::KeyJ);
            settings.update_aim(&mut aim, &keys, &mouse);
            mouse.press(MouseButton::Right);
            settings.update_aim(&mut aim, &keys, &mouse);
            assert!(aim.active);
            aim.block();
            assert!(!aim.active);
            mouse.release(MouseButton::Right);
        }
    }

    #[test]
    fn aim_row_captures_keyboard_and_mouse_and_clears_the_alternate() {
        let mut settings = Settings::fresh();
        settings.open = true;
        settings.category = Category::Weapons;
        let mut app = App::new();
        app.insert_resource(settings)
            .insert_resource(Detail::High)
            .insert_resource(Time::<Real>::default())
            .insert_resource(ButtonInput::<KeyCode>::default())
            .insert_resource(ButtonInput::<MouseButton>::default())
            .add_systems(Startup, setup)
            .add_systems(Update, menu);
        app.update();
        let (primary, alt) = {
            let world = app.world_mut();
            let mut query = world.query::<(Entity, &SlotButton)>();
            let mut slots = query.iter(world).filter(|(_, s)| s.target == Target::Aim);
            let find = |slot: Slot, entries: &[(Entity, Slot)]| {
                entries.iter().find(|(_, s)| *s == slot).unwrap().0
            };
            let entries = slots.by_ref().map(|(e, s)| (e, s.slot)).collect::<Vec<_>>();
            (find(Slot::Primary, &entries), find(Slot::Alt, &entries))
        };
        let click = |app: &mut App, entity: Entity, button: MouseButton| {
            let world = app.world_mut();
            world.entity_mut(entity).insert(Pressed);
            let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
            mouse.press(button);
            app.update();
            let world = app.world_mut();
            world.entity_mut(entity).remove::<Pressed>();
            let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
            mouse.release(button);
            mouse.clear();
        };
        click(&mut app, primary, MouseButton::Left);
        assert_eq!(
            app.world().resource::<Settings>().capturing,
            Some((Target::Aim, Slot::Primary))
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyJ);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
        assert_eq!(
            app.world().resource::<Settings>().draft_aim.primary,
            AimInput::Key(KeyCode::KeyJ)
        );
        click(&mut app, alt, MouseButton::Left);
        click(&mut app, alt, MouseButton::Right);
        assert_eq!(
            app.world().resource::<Settings>().draft_aim.alt,
            Some(AimInput::Mouse(MouseButton::Right))
        );
        click(&mut app, alt, MouseButton::Right);
        assert_eq!(app.world().resource::<Settings>().draft_aim.alt, None);
        let mode = app
            .world_mut()
            .query_filtered::<Entity, With<AimModeButton>>()
            .single(app.world())
            .unwrap();
        click(&mut app, mode, MouseButton::Left);
        assert_eq!(
            app.world().resource::<Settings>().draft_aim.mode,
            AimMode::Toggle
        );
    }

    #[test]
    fn settings_file_round_trips_with_readable_names() {
        let mut s = Settings::fresh();
        let fwd = s.index_of(KeyCode::KeyW).unwrap();
        s.assign(fwd, Slot::Primary, KeyCode::ArrowUp).unwrap();
        s.assign(fwd, Slot::Alt, KeyCode::Digit8).unwrap();
        let saved = saved_from(
            1.25,
            true,
            0.5,
            &s.draft_bindings,
            s.draft_aim,
            s.draft_graphics,
        );
        let text = to_text(&saved);
        assert!(text.contains("\nmove_forward = ArrowUp, 8\n"), "{text}");
        assert!(text.contains("\nmove_backward = S\n"), "{text}");
        assert!(text.contains("sensitivity = 1.25\ninvert_mouse = true\nvolume = 0.50\n"));
        let back = from_text(&text);
        assert_eq!(
            (back.sensitivity, back.invert, back.volume),
            (1.25, true, 0.5)
        );
        assert_eq!(bindings_from_saved(&back), s.draft_bindings);
    }

    #[test]
    fn match_recording_is_off_until_turned_on_in_the_file() {
        assert!(!from_text("volume = 0.3\n").record_matches);
        let on = from_text("record_matches = true\n");
        assert!(on.record_matches);
        let text = to_text(&on);
        assert!(text.contains("\nrecord_matches = true\n"), "{text}");
        assert!(from_text(&text).record_matches);
        assert!(!from_text("record_matches = yes please\n").record_matches);
    }

    #[test]
    fn the_game_starts_borderless_until_the_file_says_windowed() {
        assert!(from_text("volume = 0.3\n").fullscreen);
        let old: SavedConfig = serde_json::from_str(r#"{"volume":0.4}"#).unwrap();
        assert!(old.fullscreen);
        let windowed = from_text("fullscreen = false\n");
        assert!(!windowed.fullscreen);
        let text = to_text(&windowed);
        assert!(text.contains("\nfullscreen = false\n"), "{text}");
        assert!(!from_text(&text).fullscreen);
        assert!(from_text("fullscreen = maybe\n").fullscreen);
    }

    #[test]
    fn binoculars_take_b_and_fire_mode_moves_to_f_for_old_settings() {
        let named = |name: &str| ACTIONS.iter().position(|a| a.name == name).unwrap();
        let (fire, glasses) = (named("Toggle fire mode"), named("Binoculars"));
        let keys = |text: &str| {
            let b = bindings_from_saved(&from_text(text));
            (b[fire].primary, b[glasses].primary)
        };
        let fresh = default_bindings();
        assert_eq!(
            (fresh[fire].primary, fresh[glasses].primary),
            (KeyCode::KeyF, KeyCode::KeyB)
        );
        // Every older settings.cfg lists fire mode on B: it moves to F.
        assert_eq!(
            keys("[keys]\ntoggle_fire_mode = B\n"),
            (KeyCode::KeyF, KeyCode::KeyB)
        );
        // A fire mode the player moved elsewhere stays where they put it.
        assert_eq!(
            keys("[keys]\ntoggle_fire_mode = M\n"),
            (KeyCode::KeyM, KeyCode::KeyB)
        );
        // With F put to other use, fire mode keeps B rather than steal it.
        let (mode, binoculars) = keys("[keys]\ntoggle_fire_mode = B\nnight_vision = F\n");
        assert_eq!(mode, KeyCode::KeyB);
        assert!(![KeyCode::KeyB, KeyCode::KeyF].contains(&binoculars));
        // Once saved with the binoculars, B on fire mode is a choice.
        assert_eq!(
            keys("[keys]\ntoggle_fire_mode = B\nbinoculars = J\n"),
            (KeyCode::KeyB, KeyCode::KeyJ)
        );
        // The rewritten file keeps the move and lists both.
        let text = to_text(&from_text("[keys]\ntoggle_fire_mode = B\n"));
        assert!(text.contains("\ntoggle_fire_mode = F\n"), "{text}");
        assert!(text.contains("\nbinoculars = B\n"), "{text}");
        // Older JSON settings, converted to settings.cfg, keep it too.
        let json: SavedConfig = migrate_fire_mode(
            serde_json::from_str(r#"{"bindings":{"KeyB":{"primary":"KeyB"}}}"#).unwrap(),
        );
        assert!(to_text(&json).contains("\ntoggle_fire_mode = F\n"));
        let again = bindings_from_saved(&from_text(&text));
        assert_eq!(again[glasses].primary, KeyCode::KeyB);
        // The older JSON settings saved fire mode under its old default, B.
        let json: SavedConfig =
            serde_json::from_str(r#"{"bindings":{"KeyB":{"primary":"KeyP"}}}"#).unwrap();
        let b = bindings_from_saved(&json);
        assert_eq!(
            (b[fire].primary, b[glasses].primary),
            (KeyCode::KeyP, KeyCode::KeyB)
        );
    }

    #[test]
    fn hand_edits_parse_loosely_and_skip_mistakes() {
        let cfg = from_text(
            "volume = 0.3\nsensitivity = fast\n\n[Keys]\n  Move_Forward = keyi , home\n\
             strafe_left = Banana\nfly = Space\nmove_backward = Escape\n",
        );
        assert_eq!((cfg.volume, cfg.sensitivity), (0.3, 1.0));
        let bindings = bindings_from_saved(&cfg);
        let at = |k| ACTIONS.iter().position(|a| a.default_primary == k).unwrap();
        assert_eq!(bindings[at(KeyCode::KeyW)].primary, KeyCode::KeyI);
        assert_eq!(bindings[at(KeyCode::KeyW)].alt, Some(KeyCode::Home));
        assert_eq!(
            bindings[at(KeyCode::KeyA)].primary,
            KeyCode::KeyA,
            "bad key keeps default"
        );
        assert_eq!(
            bindings[at(KeyCode::KeyS)].primary,
            KeyCode::KeyS,
            "reserved key refused"
        );
    }

    #[test]
    fn scoreboard_respects_alternate_keys_and_legacy_tab_bindings() {
        let mut settings = Settings::fresh();
        let mut keys = ButtonInput::default();
        keys.press(KeyCode::Tab);
        assert!(settings.scoreboard_held(&keys));
        settings.bindings[0].alt = Some(KeyCode::Tab);
        assert!(!settings.scoreboard_held(&keys));
        let index = settings.index_of(KeyCode::Tab).unwrap();
        settings.bindings[index].alt = Some(KeyCode::KeyP);
        keys.press(KeyCode::KeyP);
        assert!(settings.scoreboard_held(&keys));
    }

    #[test]
    fn every_action_has_a_unique_file_name() {
        let ids: std::collections::HashSet<_> = ACTIONS.iter().map(|a| action_id(a.name)).collect();
        assert_eq!(ids.len(), ACTIONS.len());
    }

    #[test]
    fn defaults_resolve_through_pressed_and_label() {
        let s = Settings::fresh();
        let mut keys = ButtonInput::<KeyCode>::default();
        press(&mut keys, KeyCode::KeyW);
        assert!(s.pressed(&keys, KeyCode::KeyW));
        assert!(!s.pressed(&keys, KeyCode::KeyA));
        assert_eq!(s.label(KeyCode::KeyW), "W");
        assert_eq!(s.label(KeyCode::ShiftLeft), "LShift");
    }

    #[test]
    fn sprint_resolves_both_shift_keys() {
        let s = Settings::fresh();
        let mut keys = ButtonInput::<KeyCode>::default();
        press(&mut keys, KeyCode::ShiftRight);
        assert!(s.pressed(&keys, KeyCode::ShiftLeft));
    }

    #[test]
    fn assign_remaps_primary_and_the_resolver_follows() {
        let mut s = Settings::fresh();
        let i = s.index_of(KeyCode::KeyW).unwrap();
        s.assign(i, Slot::Primary, KeyCode::ArrowUp).unwrap();
        // Draft only — active bindings are untouched until apply.
        let mut keys = ButtonInput::<KeyCode>::default();
        press(&mut keys, KeyCode::ArrowUp);
        assert!(!s.pressed(&keys, KeyCode::KeyW));
        // Apply (without writing to disk) by copying draft → active.
        s.bindings = s.draft_bindings.clone();
        assert!(s.pressed(&keys, KeyCode::ArrowUp));
        assert_eq!(s.label(KeyCode::KeyW), "Up");
    }

    #[test]
    fn primary_primary_collision_swaps() {
        let mut s = Settings::fresh();
        let fwd = s.index_of(KeyCode::KeyW).unwrap();
        let back = s.index_of(KeyCode::KeyS).unwrap();
        // Assign S's current key (KeyS) to Move forward's primary -> swap.
        s.assign(fwd, Slot::Primary, KeyCode::KeyS).unwrap();
        assert_eq!(s.draft_bindings[fwd].primary, KeyCode::KeyS);
        assert_eq!(s.draft_bindings[back].primary, KeyCode::KeyW);
    }

    #[test]
    fn primary_overwrites_another_alt() {
        let mut s = Settings::fresh();
        let sprint = s.index_of(KeyCode::ShiftLeft).unwrap();
        assert_eq!(s.draft_bindings[sprint].alt, Some(KeyCode::ShiftRight));
        let back = s.index_of(KeyCode::KeyS).unwrap();
        // Rebind Move backward primary to ShiftRight - sprint's alt should clear.
        s.assign(back, Slot::Primary, KeyCode::ShiftRight).unwrap();
        assert_eq!(s.draft_bindings[back].primary, KeyCode::ShiftRight);
        assert_eq!(s.draft_bindings[sprint].alt, None);
    }

    #[test]
    fn alt_to_other_primary_is_refused() {
        let mut s = Settings::fresh();
        let sprint = s.index_of(KeyCode::ShiftLeft).unwrap();
        let err = s
            .assign(sprint, Slot::Alt, KeyCode::KeyW)
            .expect_err("binding a primary into an alt slot must fail");
        assert!(err.contains("primary"));
        // Original alt intact.
        assert_eq!(s.draft_bindings[sprint].alt, Some(KeyCode::ShiftRight));
    }

    #[test]
    fn reserved_keys_cannot_be_bound() {
        let mut s = Settings::fresh();
        let fwd = s.index_of(KeyCode::KeyW).unwrap();
        assert!(s.assign(fwd, Slot::Primary, KeyCode::Escape).is_err());
        assert!(s.assign(fwd, Slot::Primary, KeyCode::F3).is_err());
        assert!(s.assign(fwd, Slot::Primary, KeyCode::F8).is_err());
        assert!(s.assign(fwd, Slot::Alt, KeyCode::Enter).is_err());
    }

    #[test]
    fn leaving_audio_with_esc_keeps_and_saves_the_volume() {
        for (steps, level) in [(20, 0.), (13, 0.35), (0, 1.)] {
            let mut s = Settings::fresh();
            s.open = true;
            for _ in 0..steps {
                static_dispatch(&mut s, Action::Volume(-VOLUME_STEP));
            }
            s.draft_sensitivity = 2.5;
            s.leave();
            assert!(!s.open);
            assert!((s.volume() - level).abs() < 1e-4, "{level}: {}", s.volume());
            assert!(
                (s.volume - level).abs() < 1e-4,
                "{level} becomes the setting"
            );
            assert_eq!(s.draft_sensitivity, 1.0, "other drafts are discarded");
            // What is saved reads back as the same level.
            let reloaded = from_text(&to_text(&s.saved()));
            assert!((reloaded.volume - level).abs() < 1e-4, "{level} reloads");
            assert_eq!(reloaded.sensitivity, 1.0);
        }
        // Esc in the menu leaves the same way.
        let mut settings = Settings::fresh();
        settings.open = true;
        static_dispatch(&mut settings, Action::Volume(-VOLUME_STEP));
        let mut app = App::new();
        app.insert_resource(settings)
            .insert_resource(Detail::High)
            .insert_resource(Time::<Real>::default())
            .insert_resource(ButtonInput::<KeyCode>::default())
            .insert_resource(ButtonInput::<MouseButton>::default())
            .add_systems(Startup, setup)
            .add_systems(Update, menu);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        app.update();
        let s = app.world().resource::<Settings>();
        assert!(!s.open, "Esc closes the menu");
        assert!(
            (s.volume - 0.95).abs() < 1e-4,
            "and keeps the volume: {}",
            s.volume
        );
        // Cancel still puts the volume back.
        let mut s = Settings::fresh();
        static_dispatch(&mut s, Action::Volume(-VOLUME_STEP));
        static_dispatch(&mut s, Action::Cancel);
        assert_eq!(s.volume(), 1.);
        // Esc without a change writes nothing.
        let mut s = Settings::fresh();
        s.status.clear();
        s.leave();
        assert!(s.status.is_empty(), "no save: {:?}", s.status);
    }

    #[test]
    fn an_installed_game_keeps_its_settings_whatever_folder_launches_it() {
        let root = std::env::temp_dir().join(format!("fc-settings-root-{}", std::process::id()));
        let installed = root.join("First Contact");
        let dev = root.join("target/release");
        std::fs::create_dir_all(installed.join("assets")).unwrap();
        std::fs::create_dir_all(&dev).unwrap();
        let checkout = Some(root.join("checkout"));
        assert_eq!(
            settings_root(Some(installed.join("first-contact")), checkout.clone()),
            Some(installed.clone()),
            "an installed game ignores the launch folder"
        );
        assert_eq!(
            settings_root(Some(installed.join("first-contact")), None),
            Some(installed)
        );
        assert_eq!(
            settings_root(Some(dev.join("first-contact")), checkout.clone()),
            checkout,
            "a development build keeps its checkout's settings"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cancel_reverts_draft_and_defaults_restores_bindings() {
        let mut s = Settings::fresh();
        let fwd = s.index_of(KeyCode::KeyW).unwrap();
        s.assign(fwd, Slot::Primary, KeyCode::ArrowUp).unwrap();
        s.draft_sensitivity = 2.5;
        s.draft_invert = true;
        s.cancel();
        assert_eq!(s.draft_bindings[fwd].primary, KeyCode::KeyW);
        assert_eq!(s.draft_sensitivity, 1.0);
        assert!(!s.draft_invert);
        s.draft_sensitivity = 3.0;
        s.draft_invert = true;
        s.restore_defaults();
        assert_eq!(s.draft_sensitivity, 1.0);
        assert!(!s.draft_invert);
    }

    #[test]
    fn volume_steps_to_mute_and_back_and_only_apply_saves_it() {
        let mut s = Settings::fresh();
        for _ in 0..25 {
            static_dispatch(&mut s, Action::Volume(-VOLUME_STEP));
        }
        assert_eq!(s.volume(), 0.);
        assert_eq!(volume_label(s.volume()), "Muted");
        assert!(s.draft_changed());
        static_dispatch(&mut s, Action::Volume(VOLUME_STEP));
        assert_eq!(volume_label(s.volume()), "5%");
        s.cancel();
        assert_eq!(s.volume(), 1.);
        for _ in 0..3 {
            static_dispatch(&mut s, Action::Volume(VOLUME_STEP));
        }
        assert_eq!(volume_label(s.volume()), "100%");
        // Settings written before the volume existed load at full volume.
        let old: SavedConfig = serde_json::from_str(r#"{"sensitivity":1.5}"#).unwrap();
        assert_eq!(old.volume, 1.);
    }

    #[test]
    fn clear_alt_removes_only_the_alt() {
        let mut s = Settings::fresh();
        let sprint = s.index_of(KeyCode::ShiftLeft).unwrap();
        s.clear_alt(sprint);
        assert_eq!(s.draft_bindings[sprint].alt, None);
        assert_eq!(s.draft_bindings[sprint].primary, KeyCode::ShiftLeft);
    }

    #[test]
    fn stored_bindings_round_trip_through_tokens() {
        let mut bindings = default_bindings();
        bindings[0].primary = KeyCode::ArrowUp;
        bindings[1].primary = KeyCode::ArrowDown;
        let saved = saved_from(
            1.75,
            true,
            0.4,
            &bindings,
            AimBinding::default(),
            Detail::High,
        );
        let restored = bindings_from_saved(&saved);
        assert_eq!(restored[0].primary, KeyCode::ArrowUp);
        assert_eq!(restored[1].primary, KeyCode::ArrowDown);
        assert_eq!(saved.sensitivity, 1.75);
        assert!(saved.invert);
        assert_eq!(saved.volume, 0.4);
        // JSON round-trips without dropping a slot.
        let json = serde_json::to_vec(&saved).unwrap();
        let back: SavedConfig = serde_json::from_slice(&json).unwrap();
        assert_eq!(back.volume, 0.4);
        let again = bindings_from_saved(&back);
        assert_eq!(again, restored);
    }

    #[test]
    fn unknown_keys_fall_back_to_the_default_resolver() {
        let s = Settings::fresh();
        let mut keys = ButtonInput::<KeyCode>::default();
        press(&mut keys, KeyCode::F7);
        // F7 is not in the action table at all; the fallback path reports it
        // through the raw input without a crash.
        assert!(s.pressed(&keys, KeyCode::F7));
        assert_eq!(s.label(KeyCode::F7), "F7");
    }

    #[test]
    fn same_slot_reassign_is_a_noop() {
        let mut s = Settings::fresh();
        let fwd = s.index_of(KeyCode::KeyW).unwrap();
        s.assign(fwd, Slot::Primary, KeyCode::KeyW).unwrap();
        assert_eq!(s.draft_bindings[fwd].primary, KeyCode::KeyW);
    }

    #[test]
    fn reserved_predicate_rejects_the_expected_set() {
        for k in [KeyCode::F3, KeyCode::F8, KeyCode::Escape, KeyCode::Enter] {
            assert!(reserved(k), "{k:?} must stay reserved");
        }
        for k in [KeyCode::KeyA, KeyCode::ShiftLeft, KeyCode::Space] {
            assert!(!reserved(k));
        }
    }
}
