//! F1 Settings › STORAGE: the folder for downloaded maps and their assets
//! (#197).
//!
//! The panel shows the folder in use and why: the platform default, the
//! player's choice, or the `FIRST_CONTACT_MAP_CACHE` override, which wins.
//! The player can open the folder, type or paste another one, or restore
//! the default. A folder is used only after it has been created and written
//! to; files in the previous folder are kept.
use super::net::map_cache::{self, Source};
use super::settings::{Settings, pal, text_small};
use crate::client::hud_style::Button;
use bevy::{
    input::keyboard::{Key, KeyboardInput},
    prelude::*,
};
use std::path::{Path, PathBuf};

/// The longest path the field accepts, in characters.
const MAX_PATH: usize = 1024;

#[derive(Component)]
pub(super) struct InUse;
#[derive(Component)]
pub(super) struct Origin;
#[derive(Component)]
pub(super) struct Field;
#[derive(Component)]
pub(super) struct FieldText;
#[derive(Component)]
pub(super) struct Message;
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Use,
    Open,
    Default,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Use => "USE THIS FOLDER",
            Self::Open => "OPEN FOLDER",
            Self::Default => "RESTORE DEFAULT",
        }
    }
}

#[derive(Default)]
pub(super) struct Form {
    shown: bool,
    typed: String,
    focused: bool,
    message: String,
    error: bool,
}

pub(super) fn build(body: &mut ChildSpawnerCommands) {
    body.spawn(text_small("Map cache", pal::AMBER, 20.));
    body.spawn(text_small(
        "Maps, scenes and textures downloaded from servers are kept here and reused on \
         the next join. Bundled game files are never stored here.",
        pal::TEXT_MUTED,
        13.,
    ));
    body.spawn((InUse, text_small("", pal::TEXT, 15.)));
    body.spawn((Origin, text_small("", pal::TEXT_MUTED, 13.)));
    body.spawn(text_small(
        "Folder (type or paste a full path, then press Enter):",
        pal::AMBER_SOFT,
        13.,
    ));
    body.spawn((
        Field,
        Button,
        Node {
            padding: UiRect::axes(px(12), px(8)),
            border: UiRect::all(px(1)),
            ..default()
        },
        BorderColor::all(pal::KEY_BORDER),
        BackgroundColor(pal::KEY_BG),
    ))
    .with_child((FieldText, text_small("", pal::TEXT, 14.)));
    body.spawn(Node {
        column_gap: px(12),
        ..default()
    })
    .with_children(|row| {
        for action in [Action::Use, Action::Open, Action::Default] {
            row.spawn((
                action,
                Button,
                Node {
                    padding: UiRect::axes(px(16), px(8)),
                    ..default()
                },
                BackgroundColor(pal::ROW),
            ))
            .with_child(text_small(action.label(), pal::AMBER, 13.));
        }
    });
    body.spawn((Message, text_small("", pal::TEXT_MUTED, 13.)));
    body.spawn(text_small(
        "Changing folders does not move or delete files in the old one.",
        pal::TEXT_FAINT,
        12.,
    ));
}

/// A typed folder as a path. `~` stands for the home folder.
fn typed_path(text: &str, home: Option<&Path>) -> Option<PathBuf> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let rest = text
        .strip_prefix('~')
        .filter(|r| r.is_empty() || r.starts_with(['/', '\\']));
    Some(match (rest, home) {
        (Some(rest), Some(home)) => home.join(rest.trim_start_matches(['/', '\\'])),
        _ => PathBuf::from(text),
    })
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// Why this folder is the one in use, and whether it works.
fn describe(location: Option<&(PathBuf, Source)>, chosen: Option<&Path>) -> String {
    let Some((dir, source)) = location else {
        return "No cache folder: downloads are kept only until the game closes.".into();
    };
    let origin = match source {
        Source::Default => "This is the platform default.".to_owned(),
        Source::Chosen => "You chose this folder.".to_owned(),
        Source::Override => format!(
            "Set by the {} environment variable, which takes precedence{}.",
            map_cache::OVERRIDE,
            chosen.map_or(String::new(), |c| format!(
                " over your choice ({})",
                c.display()
            ))
        ),
    };
    let state = if !dir.exists() {
        " It is created when the first map downloads.".to_owned()
    } else {
        match map_cache::prepare(dir) {
            Ok(()) => String::new(),
            Err(e) => format!(
                " It cannot be written to ({e}): downloads are not kept. Choose another folder \
                 or fix its permissions."
            ),
        }
    };
    origin + &state
}

/// Opens `dir` in the platform's file manager.
fn reveal(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener)
        .arg(dir)
        .spawn()
        .map(drop)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update(
    mut form: Local<Form>,
    mut settings: ResMut<Settings>,
    keys: Res<ButtonInput<KeyCode>>,
    mut keyboard: MessageReader<KeyboardInput>,
    field: Query<&Interaction, (Changed<Interaction>, With<Field>)>,
    actions: Query<(&Interaction, &Action), Changed<Interaction>>,
    mut texts: ParamSet<(
        Single<&mut Text, With<InUse>>,
        Single<&mut Text, With<Origin>>,
        Single<&mut Text, With<FieldText>>,
        Single<(&mut Text, &mut TextColor), With<Message>>,
    )>,
    mut borders: Single<&mut BorderColor, With<Field>>,
) {
    if !settings.storage_open() {
        form.shown = false;
        form.focused = false;
        keyboard.clear();
        return;
    }
    let location = map_cache::location();
    let mut refresh = !form.shown;
    if !form.shown {
        form.shown = true;
        form.message.clear();
        form.typed = location
            .as_ref()
            .map(|(dir, _)| dir.display().to_string())
            .unwrap_or_default();
    }
    if field.iter().any(|i| *i == Interaction::Pressed) {
        form.focused = true;
    }
    let mut action = actions
        .iter()
        .find(|(i, _)| **i == Interaction::Pressed)
        .map(|(_, a)| *a);
    if action.is_some() {
        form.focused = false;
    }
    if form.focused {
        let paste = keys.just_pressed(KeyCode::KeyV)
            && keys.any_pressed([
                KeyCode::ControlLeft,
                KeyCode::ControlRight,
                KeyCode::SuperLeft,
                KeyCode::SuperRight,
            ]);
        for event in keyboard.read().filter(|e| e.state.is_pressed()) {
            match &event.logical_key {
                Key::Enter => action = Some(Action::Use),
                Key::Backspace => {
                    form.typed.pop();
                }
                _ if paste => {}
                _ => {
                    if let Some(text) = &event.text {
                        let room = MAX_PATH.saturating_sub(form.typed.chars().count());
                        let typed: String = text
                            .chars()
                            .filter(|c| !c.is_control())
                            .take(room)
                            .collect();
                        form.typed.push_str(&typed);
                    }
                }
            }
        }
        if paste {
            match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                Ok(text) => {
                    form.typed = text
                        .lines()
                        .next()
                        .unwrap_or_default()
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(MAX_PATH)
                        .collect();
                }
                Err(e) => (form.message, form.error) = (format!("Paste failed: {e}"), true),
            }
        }
    } else {
        keyboard.clear();
    }
    if let Some(action) = action {
        refresh = true;
        let result = match action {
            Action::Use => match typed_path(&form.typed, home().as_deref()) {
                None => Err("Type a folder first.".to_owned()),
                Some(dir) => settings
                    .use_map_cache(Some(dir.clone()))
                    .map(|()| format!("Downloads now go to {}.", dir.display())),
            },
            Action::Default => settings.use_map_cache(None).map(|()| {
                let location = map_cache::location();
                if let Some((dir, Source::Default)) = &location {
                    form.typed = dir.display().to_string();
                }
                "Restored the default folder.".to_owned()
            }),
            Action::Open => match &location {
                Some((dir, _)) => reveal(dir)
                    .map(|()| format!("Opened {}.", dir.display()))
                    .map_err(|e| format!("Cannot open {}: {e}.", dir.display())),
                None => Err("There is no cache folder to open.".to_owned()),
            },
        };
        let overridden = matches!(map_cache::location(), Some((_, Source::Override)));
        (form.message, form.error) = match result {
            Ok(_) if overridden && action != Action::Open => (
                format!(
                    "Saved. {} still takes precedence until it is unset.",
                    map_cache::OVERRIDE
                ),
                false,
            ),
            Ok(text) => (text, false),
            Err(text) => (text, true),
        };
    }
    if refresh {
        let location = map_cache::location();
        texts.p0().0 = location.as_ref().map_or_else(
            || "In use: none".to_owned(),
            |(dir, _)| format!("In use: {}", dir.display()),
        );
        texts.p1().0 = describe(location.as_ref(), settings.map_cache());
        let (mut text, mut color) = texts.p3().into_inner();
        text.0 = form.message.clone();
        color.0 = if form.error {
            pal::AMBER
        } else {
            pal::TEXT_MUTED
        };
    }
    let caret = if form.focused { "|" } else { "" };
    let shown = format!("{}{caret}", form.typed);
    if texts.p2().0 != shown {
        texts.p2().0 = shown;
    }
    let border = if form.focused {
        pal::AMBER
    } else {
        pal::KEY_BORDER
    };
    if borders.top != border {
        **borders = BorderColor::all(border);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_folder_expands_the_home_folder() {
        let home = Path::new("/home/player");
        assert_eq!(typed_path("  ", Some(home)), None);
        assert_eq!(
            typed_path(" ~/games/fc cache ", Some(home)),
            Some(home.join("games/fc cache"))
        );
        assert_eq!(typed_path("~", Some(home)), Some(home.to_path_buf()));
        assert_eq!(
            typed_path("~other/x", Some(home)),
            Some(PathBuf::from("~other/x"))
        );
        assert_eq!(
            typed_path("/srv/maps", None),
            Some(PathBuf::from("/srv/maps"))
        );
    }

    #[test]
    fn the_description_names_the_source_and_a_missing_folder() {
        let missing = std::env::temp_dir().join(format!("fc-missing-{}", std::process::id()));
        let text = describe(Some(&(missing.clone(), Source::Default)), None);
        assert!(text.contains("platform default"), "{text}");
        assert!(text.contains("created when the first map"), "{text}");
        assert!(!missing.exists(), "describing must not create the folder");
        let text = describe(
            Some(&(missing, Source::Override)),
            Some(Path::new("/chosen")),
        );
        assert!(text.contains(map_cache::OVERRIDE), "{text}");
        assert!(text.contains("/chosen"), "{text}");
        assert!(describe(None, None).contains("No cache folder"));
    }
}
