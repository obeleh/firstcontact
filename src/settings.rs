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
//! edit it in any text editor. When that folder is not writable the game
//! falls back to `settings.json` in the OS user config directory. The
//! menu system runs in `PreUpdate` before the gameplay input system so the
//! client sees a consistent snapshot every frame.

use bevy::input::ButtonInput;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Key catalogue
// ---------------------------------------------------------------------------
//
// Only keys that make sense as gameplay bindings are rebindable. F1/F2/F3/Escape
// and Enter/NumpadEnter are reserved by the client (menu, server browser,
// chat, release cursor) and must never leak into a slot.

fn reserved(k: KeyCode) -> bool {
    matches!(
        k,
        KeyCode::F1
            | KeyCode::F2
            | KeyCode::F3
            | KeyCode::F8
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
            name: "40mm launcher",
            detail: "Grenadier only. Hold the launcher; fire sends a 40mm round.",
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
            name: "Reload",
            detail: "Insert a fresh magazine. The animation holds through corrections.",
            default_primary: KeyR,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Weapons,
            name: "Toggle fire mode",
            detail: "Switch between semi-automatic and automatic fire.",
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
            name: "Reveal soldiers",
            detail: "Hide left-side undergrowth and uncover distance markers.",
            default_primary: KeyH,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Utility,
            name: "Inspect last shot",
            detail: "Draw the muzzle path, aim ray and impact point from the last shot.",
            default_primary: KeyF,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Utility,
            name: "Toggle calibration",
            detail: "Disable recoil for calibration. Toggle again to restore it.",
            default_primary: KeyC,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Utility,
            name: "Reset range (offline)",
            detail: "Return dummies, ammunition and position to the spawn state.",
            default_primary: KeyT,
            default_alt: None,
        },
        ActionSpec {
            category: Category::Utility,
            name: "Night vision",
            detail: "Toggle night vision goggles for low-light visibility.",
            default_primary: KeyN,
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

fn default_bindings() -> Vec<Binding> {
    ACTIONS
        .iter()
        .map(|a| Binding {
            primary: a.default_primary,
            alt: a.default_alt,
        })
        .collect()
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
fn game_root() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok();
    if cwd.as_ref().is_some_and(|dir| dir.join("assets").is_dir()) {
        return cwd;
    }
    std::env::current_exe().ok()?.parent().map(PathBuf::from)
}

fn text_path() -> Option<PathBuf> {
    game_root().map(|root| root.join("settings.cfg"))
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
         # F1, F2, F3, F8, Escape, Enter and ` (Backquote) are reserved.\n\n",
    );
    out += &format!("sensitivity = {:.2}\n", cfg.sensitivity);
    out += &format!("invert_mouse = {}\n", cfg.invert);
    out += &format!("volume = {:.2}\n", cfg.volume);
    out += "\n[keys]\n# action = key[, alternate key]\n";
    for action in ACTIONS {
        let token = key_token(action.default_primary);
        let stored = cfg.bindings.get(&token);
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
    };
    let mut keys = false;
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
                _ => {}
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
            key_token(action.default_primary),
            StoredBinding {
                primary: key_token(primary),
                alt: parts.next().and_then(key_from_name).map(key_token),
            },
        );
    }
    cfg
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
        };
    };
    match std::fs::read(&path) {
        Ok(bytes) => {
            serde_json::from_slice::<SavedConfig>(&bytes).unwrap_or_else(|_| SavedConfig {
                sensitivity: 1.0,
                invert: false,
                volume: 1.0,
                bindings: Default::default(),
            })
        }
        Err(_) => SavedConfig {
            sensitivity: 1.0,
            invert: false,
            volume: 1.0,
            bindings: Default::default(),
        },
    }
}

fn save_config(cfg: &SavedConfig) -> std::io::Result<()> {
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
        let token = key_token(action.default_primary);
        if let Some(stored) = cfg.bindings.get(&token) {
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

fn saved_from(sensitivity: f32, invert: bool, volume: f32, bindings: &[Binding]) -> SavedConfig {
    let mut map = std::collections::BTreeMap::new();
    for (i, action) in ACTIONS.iter().enumerate() {
        map.insert(
            key_token(action.default_primary),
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
    volume: f32,
    // Active (persisted) state.
    bindings: Vec<Binding>,
    // Draft (uncommitted) state — mirrors active until the user edits.
    draft_sensitivity: f32,
    draft_invert: bool,
    draft_volume: f32,
    draft_bindings: Vec<Binding>,
    // UI state.
    category: Category,
    selected: usize, // index in ACTIONS of the row the details panel describes
    capturing: Option<(usize, Slot)>,
    status: String,
    status_at: f32, // seconds since start when status was set
    elapsed: f32,
}

impl Default for Settings {
    fn default() -> Self {
        let saved = load_saved();
        let bindings = bindings_from_saved(&saved);
        Self {
            open: false,
            sensitivity: saved.sensitivity.clamp(0.1, 4.0),
            invert: saved.invert,
            volume: saved.volume.clamp(0., 1.),
            draft_sensitivity: saved.sensitivity.clamp(0.1, 4.0),
            draft_invert: saved.invert,
            draft_volume: saved.volume.clamp(0., 1.),
            draft_bindings: bindings.clone(),
            bindings,
            category: Category::Movement,
            selected: 0,
            capturing: None,
            status: String::new(),
            status_at: -10.,
            elapsed: 0.,
        }
    }
}

impl Settings {
    pub(super) fn bound(&self, key: KeyCode) -> bool {
        self.bindings
            .iter()
            .any(|b| b.primary == key || b.alt == Some(key))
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
    pub fn volume(&self) -> f32 {
        self.draft_volume
    }

    fn set_status(&mut self, text: impl Into<String>) {
        self.status = text.into();
        self.status_at = self.elapsed;
    }

    fn apply(&mut self) {
        self.sensitivity = self.draft_sensitivity.clamp(0.1, 4.0);
        self.invert = self.draft_invert;
        self.volume = self.draft_volume;
        self.bindings = self.draft_bindings.clone();
        match save_config(&saved_from(
            self.sensitivity,
            self.invert,
            self.volume,
            &self.bindings,
        )) {
            Ok(()) => self.set_status("Saved."),
            Err(err) => self.set_status(format!("Save failed: {err}")),
        }
    }

    fn cancel(&mut self) {
        self.draft_sensitivity = self.sensitivity;
        self.draft_invert = self.invert;
        self.draft_volume = self.volume;
        self.draft_bindings = self.bindings.clone();
        self.capturing = None;
        self.status.clear();
    }

    fn restore_defaults(&mut self) {
        self.draft_bindings = default_bindings();
        self.draft_sensitivity = 1.0;
        self.draft_invert = false;
        self.draft_volume = 1.0;
        self.capturing = None;
        self.set_status("Defaults restored. Apply to save.");
    }

    fn draft_changed(&self) -> bool {
        self.draft_sensitivity != self.sensitivity
            || self.draft_invert != self.invert
            || self.draft_volume != self.volume
            || self.draft_bindings != self.bindings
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

mod pal {
    use bevy::prelude::Color;
    pub const BACKDROP: Color = Color::srgba(0.015, 0.025, 0.022, 0.86);
    pub const PANEL: Color = Color::srgba(0.058, 0.072, 0.066, 0.98);
    pub const PANEL_DEEP: Color = Color::srgba(0.038, 0.050, 0.046, 1.0);
    pub const PANEL_HEADER: Color = Color::srgba(0.045, 0.058, 0.054, 1.0);
    pub const ROW: Color = Color::srgba(0.070, 0.088, 0.080, 1.0);
    pub const ROW_ALT: Color = Color::srgba(0.058, 0.074, 0.067, 1.0);
    pub const ROW_SELECTED: Color = Color::srgba(0.145, 0.108, 0.048, 1.0);
    pub const ROW_HOVER: Color = Color::srgba(0.104, 0.090, 0.056, 1.0);
    pub const KEY_BG: Color = Color::srgba(0.027, 0.036, 0.033, 1.0);
    pub const KEY_BORDER: Color = Color::srgba(0.42, 0.44, 0.40, 1.0);
    pub const AMBER: Color = Color::srgb(1.0, 0.68, 0.33);
    pub const AMBER_DIM: Color = Color::srgb(0.75, 0.48, 0.18);
    pub const AMBER_SOFT: Color = Color::srgba(0.90, 0.62, 0.26, 1.0);
    pub const TEXT: Color = Color::srgb(0.86, 0.86, 0.82);
    pub const TEXT_MUTED: Color = Color::srgb(0.54, 0.58, 0.54);
    pub const TEXT_FAINT: Color = Color::srgb(0.38, 0.43, 0.40);
    pub const APPLY_DISABLED: Color = Color::srgba(0.26, 0.26, 0.24, 1.0);
}

// ---------------------------------------------------------------------------
// UI markers
// ---------------------------------------------------------------------------

#[derive(Component)]
pub(super) struct Root;
#[derive(Component)]
struct CategoryTab(Category);
#[derive(Component)]
struct CategoryTabLabel(Category);
#[derive(Component)]
struct CategoryGroup(Category);
#[derive(Component)]
struct RowButton(usize);
#[derive(Component)]
struct RowLabel(usize); // text next to selection chevron
#[derive(Component)]
struct SlotButton {
    index: usize,
    slot: Slot,
}
#[derive(Component)]
struct SlotLabel {
    index: usize,
    slot: Slot,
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

// ---------------------------------------------------------------------------
// Small helpers for building styled nodes
// ---------------------------------------------------------------------------

fn text_small(s: &str, color: Color, size: f32) -> impl Bundle {
    (
        Text::new(s),
        TextFont {
            font_size: size,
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
        .with_children(|root| build_panel(root));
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
    ))
    .with_children(|panel| {
        build_header(panel);
        build_body(panel);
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
                    tabs.spawn((
                        Node {
                            padding: UiRect::axes(px(14), px(6)),
                            ..default()
                        },
                        BackgroundColor(pal::ROW_SELECTED),
                    ))
                    .with_children(|chip| {
                        chip.spawn(text_small("CONTROLS", pal::AMBER, 13.));
                    });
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
        .spawn(Node {
            width: percent(100),
            flex_grow: 1.,
            flex_direction: FlexDirection::Row,
            ..default()
        })
        .with_children(|body| {
            build_sidebar(body);
            build_middle(body);
            build_details(body);
        });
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
                    CategoryTabLabel(cat),
                    Text::new(cat.label()),
                    TextFont {
                        font_size: 14.,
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
                c.spawn(text_small("MOVEMENT", pal::TEXT_FAINT, 11.));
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
                for (row_pos, i) in ACTIONS
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.category == cat)
                    .map(|(i, _)| i)
                    .enumerate()
                {
                    build_action_row(group, i, row_pos);
                }
            });
        }
        mid.spawn((
            StatusLabel,
            Text::new(""),
            TextFont {
                font_size: 12.,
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
            c.spawn(text_small(
                "Press a key to assign. Esc to cancel. Right-click an alt slot to clear it.",
                pal::AMBER,
                12.,
            ));
        });
    });
}

fn build_action_row(group: &mut ChildSpawnerCommands, index: usize, row_pos: usize) {
    let bg = if row_pos % 2 == 0 {
        pal::ROW
    } else {
        pal::ROW_ALT
    };
    let action = &ACTIONS[index];
    group
        .spawn((
            RowButton(index),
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
                RowLabel(index),
                Text::new(action.name),
                TextFont {
                    font_size: 13.,
                    ..default()
                },
                TextColor(pal::TEXT),
                Node {
                    flex_grow: 1.,
                    ..default()
                },
            ));
            spawn_slot(row, index, Slot::Primary);
            spawn_slot(row, index, Slot::Alt);
        });
}

fn spawn_slot(row: &mut ChildSpawnerCommands, index: usize, slot: Slot) {
    row.spawn((
        SlotButton { index, slot },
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
                    SlotLabel { index, slot },
                    Text::new(""),
                    TextFont {
                        font_size: 13.,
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
                font_size: 17.,
                ..default()
            },
            TextColor(pal::AMBER),
        ));
        side.spawn((
            DetailDescription,
            Text::new(""),
            TextFont {
                font_size: 12.,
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
                                font_size: 18.,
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
    build_slider(side, "Mouse sensitivity", "1.00", markers);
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
    build_slider(side, "Master volume", "100%", markers);
}

/// A labelled value with a `-` button, a fill bar and a `+` button.
fn build_slider<V: Component, F: Component, M: Component, P: Component>(
    side: &mut ChildSpawnerCommands,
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
                    font_size: 13.,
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
            slider
                .spawn((
                    Node {
                        flex_grow: 1.,
                        height: px(6),
                        ..default()
                    },
                    BackgroundColor(pal::KEY_BG),
                ))
                .with_children(|track| {
                    track.spawn((
                        fill,
                        Node {
                            width: percent(25.),
                            height: percent(100),
                            ..default()
                        },
                        BackgroundColor(pal::AMBER),
                    ));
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
                    font_size: 12.,
                    ..default()
                },
                TextColor(pal::TEXT),
            ));
        });
    });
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

type InteractionTuple<'a> = (
    &'a Interaction,
    Option<&'a SlotButton>,
    Option<&'a RowButton>,
    Option<&'a CategoryTab>,
    Option<&'a DefaultsBtn>,
    Option<&'a CancelBtn>,
    Option<&'a ApplyBtn>,
    Option<&'a SensMinus>,
    Option<&'a SensPlus>,
    Option<&'a InvertButton>,
    Option<&'a VolumeMinus>,
    Option<&'a VolumePlus>,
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
    Option<&'a StatusLabel>,
    Option<&'a VolumeValue>,
);

type BgTuple<'a> = (
    Mut<'a, BackgroundColor>,
    Option<&'a SlotButton>,
    Option<&'a RowButton>,
    Option<&'a CategoryTab>,
    Option<&'a ApplyBtn>,
);

type NodeTuple<'a> = (
    Mut<'a, Node>,
    Option<&'a Root>,
    Option<&'a CategoryGroup>,
    Option<&'a CaptureBanner>,
    Option<&'a SensFill>,
    Option<&'a DetailPeek>,
    Option<&'a VolumeFill>,
);

pub(super) fn install(app: &mut App) {
    write_text_if_missing();
    app.add_systems(
        PreUpdate,
        menu.after(super::browser::browse).before(super::input),
    );
}
fn menu(
    mut s: ResMut<Settings>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    time: Res<Time<Real>>,
    interactions: Query<InteractionTuple>,
    mut texts: Query<TextTuple>,
    mut bgs: Query<BgTuple>,
    mut nodes: Query<NodeTuple>,
) {
    s.elapsed += time.delta_secs();

    // Always reflect `open` on the overlay even when closed so the UI is
    // consistent on the very first frame.
    for (mut node, root, group, banner, ..) in nodes.iter_mut() {
        if root.is_some() {
            node.display = if s.open { Display::Flex } else { Display::None };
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

    if !s.open {
        s.capturing = None;
        return;
    }

    // --- 1. Capture: the very next allowed key assigns to the open slot ------
    if let Some((index, slot)) = s.capturing {
        if keys.just_pressed(KeyCode::Escape) {
            s.capturing = None;
            s.set_status("Capture cancelled.");
        } else if let Some(k) = keys
            .get_just_pressed()
            .copied()
            .find(|k| !reserved(*k) && allowed_keys().contains(k))
        {
            match s.assign(index, slot, k) {
                Ok(()) => {
                    s.capturing = None;
                    if s.status.is_empty() {
                        s.set_status(format!("Bound to {}.", key_label(k)));
                    }
                }
                Err(err) => {
                    s.capturing = None;
                    s.set_status(err);
                }
            }
        }
    } else if keys.just_pressed(KeyCode::Escape) {
        // Escape without active capture closes without saving.
        s.cancel();
        s.open = false;
        return;
    } else if keys.just_pressed(KeyCode::Tab) {
        // Quick cycle between categories.
        let i = Category::ALL.iter().position(|c| *c == s.category).unwrap();
        let next = Category::ALL[(i + 1) % Category::ALL.len()];
        s.category = next;
        let first = s.category_actions(next).next();
        if let Some(first) = first {
            s.selected = first;
        }
    }

    // --- 2. Interaction dispatch (left-click / hover) ------------------------
    let right_just_pressed = mouse.just_pressed(MouseButton::Right);
    let mut next_capture: Option<(usize, Slot)> = s.capturing;
    let mut requested_category: Option<Category> = None;
    let mut requested_select: Option<usize> = None;
    let mut action = Action::None;
    let mut right_click_target: Option<(usize, Slot)> = None;
    for (interaction, slot, row, tab, def, cancel, apply, dec, inc, invert, quieter, louder) in
        interactions.iter()
    {
        let pressed = *interaction == Interaction::Pressed && mouse.just_pressed(MouseButton::Left);
        let hovered_or_pressed =
            *interaction == Interaction::Hovered || *interaction == Interaction::Pressed;
        if let Some(sb) = slot {
            if hovered_or_pressed && right_just_pressed {
                right_click_target = Some((sb.index, sb.slot));
            }
            if pressed && next_capture != Some((sb.index, sb.slot)) {
                next_capture = Some((sb.index, sb.slot));
                requested_select = Some(sb.index);
            }
        }
        if let Some(RowButton(i)) = row {
            if pressed {
                requested_select = Some(*i);
            }
        }
        if let Some(CategoryTab(cat)) = tab {
            if pressed {
                requested_category = Some(*cat);
            }
        }
        if def.is_some() && pressed {
            action = Action::Defaults;
        }
        if cancel.is_some() && pressed {
            action = Action::Cancel;
        }
        if apply.is_some() && pressed {
            action = Action::Apply;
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
        if quieter.is_some() && pressed {
            action = Action::Volume(-VOLUME_STEP);
        }
        if louder.is_some() && pressed {
            action = Action::Volume(VOLUME_STEP);
        }
    }

    s.capturing = next_capture;
    if let Some(cat) = requested_category {
        if cat != s.category {
            s.category = cat;
            let first = s.category_actions(cat).next();
            if let Some(first) = first {
                s.selected = first;
            }
            s.capturing = None;
        }
    }
    if let Some(i) = requested_select {
        s.selected = i;
    }
    if let Some((i, slot)) = right_click_target {
        match slot {
            Slot::Alt => s.clear_alt(i),
            Slot::Primary => s.set_status("Primary cannot be empty."),
        }
    }

    // Apply pending action after loop (only one per frame wins, latest).
    static_dispatch(&mut s, action);

    // Clear transient status after a few seconds.
    if !s.status.is_empty() && s.elapsed - s.status_at > 4.0 {
        s.status.clear();
    }

    // --- 3. Mirror state into text labels -----------------------------------
    let primary_for_selected = s.draft_bindings[s.selected].primary;
    let selected_action = &ACTIONS[s.selected];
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
        status,
        volume,
    ) in texts.iter_mut()
    {
        if let Some(SlotLabel { index, slot }) = slot_label {
            let b = &s.draft_bindings[*index];
            text.0 = match slot {
                Slot::Primary => key_label(b.primary),
                Slot::Alt => b.alt.map(key_label).unwrap_or_else(|| "+".into()),
            };
        }
        if let Some(RowLabel(i)) = row_label {
            text.0 = ACTIONS[*i].name.into();
        }
        if let Some(CategoryTabLabel(_)) = tab_label {
            // handled via color below
        }
        if title.is_some() {
            text.0 = selected_action.name.into();
        }
        if desc.is_some() {
            text.0 = selected_action.detail.into();
        }
        if chip.is_some() {
            text.0 = key_label(primary_for_selected);
        }
        if sens_val.is_some() {
            text.0 = format!("{:.2}", s.draft_sensitivity);
        }
        if invert_lbl.is_some() {
            text.0 = if s.draft_invert { "On" } else { "Off" }.into();
        }
        if status.is_some() {
            text.0 = s.status.clone();
        }
        if volume.is_some() {
            text.0 = volume_label(s.draft_volume);
        }
    }

    let selected_idx = s.selected;
    let draft_changed = s.draft_changed();

    // Marker-driven BackgroundColor updates.
    let capturing = s.capturing;
    let hovered_by = |ix: usize, sl: Slot| -> bool {
        interactions.iter().any(|(i, s, ..)| {
            s.is_some_and(|b| b.index == ix && b.slot == sl)
                && (*i == Interaction::Hovered || *i == Interaction::Pressed)
        })
    };
    let row_hovered = |ix: usize| -> bool {
        interactions.iter().any(|(i, _, r, ..)| {
            r.is_some_and(|RowButton(j)| *j == ix)
                && (*i == Interaction::Hovered || *i == Interaction::Pressed)
        })
    };
    let tab_hovered = |cat: Category| -> bool {
        interactions.iter().any(|(i, _, _, t, ..)| {
            t.is_some_and(|CategoryTab(c)| *c == cat)
                && (*i == Interaction::Hovered || *i == Interaction::Pressed)
        })
    };
    for (mut bg, slot, row, tab, apply) in bgs.iter_mut() {
        if let Some(SlotButton { index, slot: sl }) = slot {
            // The outer border (parent) is this entity; colour it to indicate
            // capture or hover.
            let col = if capturing == Some((*index, *sl)) {
                pal::AMBER
            } else if hovered_by(*index, *sl) {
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
            } else if *i % 2 == 0 {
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
        if apply.is_some() {
            *bg = BackgroundColor(if draft_changed {
                pal::AMBER
            } else {
                pal::APPLY_DISABLED
            });
        }
    }

    // Node-driven mutations (slider fill width, peek diagram visibility).
    let fill_frac = (s.draft_sensitivity.clamp(0.1, 4.0) / 4.0) * 100.0;
    let peek_visible = matches!(selected_action.name, "Peek left" | "Peek right");
    for (mut node, _root, _group, _banner, fill, peek, volume_fill) in nodes.iter_mut() {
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
    fn fresh() -> Self {
        let saved = SavedConfig {
            sensitivity: 1.0,
            invert: false,
            volume: 1.0,
            bindings: Default::default(),
        };
        let bindings = bindings_from_saved(&saved);
        Self {
            open: false,
            sensitivity: 1.0,
            invert: false,
            volume: 1.0,
            draft_sensitivity: 1.0,
            draft_invert: false,
            draft_volume: 1.0,
            draft_bindings: bindings.clone(),
            bindings,
            category: Category::Movement,
            selected: 0,
            capturing: None,
            status: String::new(),
            status_at: -10.,
            elapsed: 0.,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(keys: &mut ButtonInput<KeyCode>, k: KeyCode) {
        keys.press(k);
    }

    #[test]
    fn settings_file_round_trips_with_readable_names() {
        let mut s = Settings::fresh();
        let fwd = s.index_of(KeyCode::KeyW).unwrap();
        s.assign(fwd, Slot::Primary, KeyCode::ArrowUp).unwrap();
        s.assign(fwd, Slot::Alt, KeyCode::Digit8).unwrap();
        let saved = saved_from(1.25, true, 0.5, &s.draft_bindings);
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
        assert!(s.assign(fwd, Slot::Primary, KeyCode::F1).is_err());
        assert!(s.assign(fwd, Slot::Primary, KeyCode::F2).is_err());
        assert!(s.assign(fwd, Slot::Alt, KeyCode::Enter).is_err());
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
        let saved = saved_from(1.75, true, 0.4, &bindings);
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
        for k in [KeyCode::F1, KeyCode::F2, KeyCode::Escape, KeyCode::Enter] {
            assert!(reserved(k), "{k:?} must stay reserved");
        }
        for k in [KeyCode::KeyA, KeyCode::ShiftLeft, KeyCode::Space] {
            assert!(!reserved(k));
        }
    }
}
