//! Backquote console (#101): command output, server notices and an input
//! line. Works while you are down, unlike chat.

use super::*;

/// Lines of scrollback the overlay shows above the input.
const SHOWN: usize = 18;
/// Commands the history keeps, newest last.
const REMEMBERED: usize = 50;

/// Whether a command carries a password, so it is masked in the echo and
/// never kept in the history.
pub(super) fn secret(order: &str) -> bool {
    matches!(
        order.split_whitespace().next(),
        Some("/login" | "/admin" | "/password")
    )
}

/// The input line as shown: once a password command's name is followed by a
/// space, every character after it is an asterisk (#333).
pub(super) fn masked(line: &str) -> String {
    let start = line.len() - line.trim_start().len();
    let Some(gap) = line[start..].find(char::is_whitespace).map(|i| start + i) else {
        return line.to_owned();
    };
    if !secret(&command(&line[..gap])) {
        return line.to_owned();
    }
    let hidden = line[gap..].chars().skip(1).count();
    format!("{} {}", &line[..gap], "*".repeat(hidden))
}

/// Commands run from the console this session (#321). Up walks to older
/// ones, Down back to newer ones and then to the line being typed.
#[derive(Resource, Default)]
pub(super) struct History {
    entries: Vec<String>,
    /// The entry in the input line, while browsing.
    at: Option<usize>,
    /// What was typed before browsing started.
    draft: String,
}

impl History {
    /// Keeps a submitted command, once if it repeats the last one, and
    /// stops browsing.
    pub(super) fn record(&mut self, order: &str) {
        self.at = None;
        if secret(order) || self.entries.last().is_some_and(|last| last == order) {
            return;
        }
        if self.entries.len() >= REMEMBERED {
            self.entries.remove(0);
        }
        self.entries.push(order.to_owned());
    }

    /// Puts the next older command in `line`.
    pub(super) fn older(&mut self, line: &mut String) {
        let Some(newest) = self.entries.len().checked_sub(1) else {
            return;
        };
        let at = match self.at {
            None => {
                self.draft.clone_from(line);
                newest
            }
            Some(at) => at.saturating_sub(1),
        };
        self.at = Some(at);
        line.clone_from(&self.entries[at]);
    }

    /// Puts the next newer command in `line`, or past the newest, what was
    /// being typed.
    pub(super) fn newer(&mut self, line: &mut String) {
        let Some(at) = self.at else {
            return;
        };
        if at + 1 < self.entries.len() {
            self.at = Some(at + 1);
            line.clone_from(&self.entries[at + 1]);
        } else {
            self.at = None;
            *line = std::mem::take(&mut self.draft);
        }
    }

    /// Stops browsing; the line stays as it is.
    pub(super) fn reset(&mut self) {
        self.at = None;
        self.draft.clear();
    }
}

#[derive(Component)]
pub(super) struct ConsolePanel;
#[derive(Component)]
pub(super) struct ConsoleText;

/// The command a console line sends: a leading `/` is optional.
pub(super) fn command(line: &str) -> String {
    let line = line.trim();
    if line.starts_with('/') {
        line.to_owned()
    } else {
        format!("/{line}")
    }
}

pub(super) fn setup(mut commands: Commands) {
    commands
        .spawn((
            ConsolePanel,
            Node {
                position_type: PositionType::Absolute,
                top: px(0),
                left: px(0),
                right: px(0),
                padding: UiRect::axes(px(hud_style::PAD_X), px(hud_style::PAD_Y)),
                ..default()
            },
            BackgroundColor(hud_style::PANEL_BG),
            hud_style::panel_outline(hud_style::BORDER_NORMAL),
            GlobalZIndex(40),
            Visibility::Hidden,
        ))
        .with_child((
            ConsoleText,
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(14.),
                ..default()
            },
            TextColor(scene::color(hud_style::TEXT_PRIMARY)),
        ));
}

pub(super) fn update(
    c: Res<Controls>,
    link: Option<Res<net::Client>>,
    mut panel: Single<&mut Visibility, With<ConsolePanel>>,
    mut text: Single<&mut Text, With<ConsoleText>>,
) {
    let (Some(input), Some(link)) = (&c.console, link) else {
        panel.set_if_neq(Visibility::Hidden);
        return;
    };
    panel.set_if_neq(Visibility::Inherited);
    let lines = link.console();
    let mut out = String::new();
    for _ in lines.len()..SHOWN {
        out.push('\n');
    }
    for line in lines.iter().skip(lines.len().saturating_sub(SHOWN)) {
        out.push_str(line);
        out.push('\n');
    }
    let input = masked(input);
    out.push_str(&format!(
        "] {input}_    Enter runs | Up/Down history | ` or Esc closes | help"
    ));
    if text.0 != out {
        text.0 = out;
    }
}

#[test]
fn up_and_down_walk_the_history_and_come_back_to_the_draft() {
    let mut history = History::default();
    let mut line = String::from("/te");
    history.older(&mut line);
    assert_eq!(line, "/te", "nothing to recall yet");
    for order in ["/kill", "/role rifleman", "/role rifleman", "/status"] {
        history.record(order);
    }
    history.older(&mut line);
    assert_eq!(line, "/status");
    history.older(&mut line);
    assert_eq!(line, "/role rifleman", "a repeat is kept once");
    history.older(&mut line);
    assert_eq!(line, "/kill");
    history.older(&mut line);
    assert_eq!(line, "/kill", "the oldest stays");
    history.newer(&mut line);
    assert_eq!(line, "/role rifleman");
    history.newer(&mut line);
    history.newer(&mut line);
    assert_eq!(line, "/te", "past the newest the draft comes back");
    history.newer(&mut line);
    assert_eq!(line, "/te");
    // A recalled command can be edited and run, and is then the newest.
    history.older(&mut line);
    line.push_str(" all");
    history.record(&line);
    line.clear();
    history.older(&mut line);
    assert_eq!(line, "/status all");
}

#[test]
fn passwords_are_never_kept_and_the_history_is_bounded() {
    let mut history = History::default();
    history.record("/login admin hunter2");
    history.record("/password hunter2");
    let mut line = String::new();
    history.older(&mut line);
    assert_eq!(line, "", "no password can be recalled");
    for n in 0..REMEMBERED + 5 {
        history.record(&format!("/say {n}"));
    }
    for _ in 0..REMEMBERED + 5 {
        history.older(&mut line);
    }
    assert_eq!(line, "/say 5", "the oldest drop out");
}

#[test]
fn console_lines_become_commands() {
    assert_eq!(command("status"), "/status");
    assert_eq!(command(" /kill "), "/kill");
    assert_eq!(command("team red"), "/team red");
}

#[test]
fn admin_passwords_show_as_asterisks_and_never_reach_the_history() {
    assert_eq!(masked("/admin"), "/admin");
    assert_eq!(masked("/admin "), "/admin ");
    assert_eq!(masked("/admin hunter 2"), "/admin ********");
    assert_eq!(masked("admin pw"), "admin **");
    assert_eq!(masked("  /login abc"), "  /login ***");
    assert_eq!(masked("/password new"), "/password ***");
    assert_eq!(masked("/administer x"), "/administer x");
    assert_eq!(masked("/name Ann"), "/name Ann");
    let mut history = History::default();
    history.record("/status");
    history.record(&command("admin hunter22"));
    let mut line = String::new();
    history.older(&mut line);
    assert_eq!(line, "/status", "Up skips the password");
    history.older(&mut line);
    assert_eq!(line, "/status");
}
