//! Backquote console (#101): command output, server notices and an input
//! line. Works while you are down, unlike chat.

use super::*;

/// Lines of scrollback the overlay shows above the input.
const SHOWN: usize = 18;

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
                font_size: 14.,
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
    out.push_str(&format!(
        "] {input}_    Enter runs | ` or Esc closes | help"
    ));
    if text.0 != out {
        text.0 = out;
    }
}

#[test]
fn console_lines_become_commands() {
    assert_eq!(command("status"), "/status");
    assert_eq!(command(" /kill "), "/kill");
    assert_eq!(command("team red"), "/team red");
}
