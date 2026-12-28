//! Freeze time (#257): the countdown under the match banner while the server
//! holds everyone at spawn, ticks on the last three seconds, and a ROUND
//! START banner and chime when the round unlocks.
use super::{Controls, Sound, hud_style, scene};
use crate::net::{self, DT, Match, Phase};
use bevy::prelude::*;

/// Seconds the ROUND START banner stays up.
const START_BANNER: f32 = 1.5;

/// What the panel says on `tick`, if anything.
pub fn caption(game: Match, tick: u64) -> Option<String> {
    if game.phase != Phase::Live || game.freeze == 0 {
        return None;
    }
    if game.frozen(tick) {
        let left = (game.freeze_until - tick) as f32 * DT;
        return Some(if left > 3. {
            format!("ROUND STARTS IN {}", left.ceil())
        } else {
            format!("{left:.1}")
        });
    }
    let since = (tick - game.freeze_until) as f32 * DT;
    (since < START_BANNER).then(|| "ROUND START".to_owned())
}

/// Whole seconds of freeze time left on `tick`, counting the last part-second.
fn seconds_left(game: Match, tick: u64) -> u64 {
    game.freeze_until.saturating_sub(tick).div_ceil(64)
}

#[derive(Component)]
pub struct Panel;
#[derive(Component)]
pub struct Caption;

pub fn setup(mut commands: Commands) {
    commands
        .spawn((
            Panel,
            Node {
                position_type: PositionType::Absolute,
                display: Display::None,
                top: px(108),
                width: percent(100.),
                justify_content: JustifyContent::Center,
                ..default()
            },
            bevy::ui::FocusPolicy::Pass,
        ))
        .with_child((
            Node {
                padding: UiRect::axes(px(hud_style::PAD_X * 2.), px(hud_style::PAD_Y)),
                ..default()
            },
            BackgroundColor(hud_style::PANEL_BG),
            hud_style::panel_outline(hud_style::BORDER_WARN),
            children![(
                Caption,
                Text::default(),
                TextFont {
                    font_size: FontSize::Px(30.),
                    ..default()
                },
                TextColor(scene::color(hud_style::WARN_AMBER)),
            )],
        ));
}

pub fn hud(
    link: Option<Res<net::Client>>,
    mut panel: Single<&mut Node, With<Panel>>,
    mut label: Single<(&mut Text, &mut TextColor), With<Caption>>,
) {
    let text = link
        .filter(|l| l.error.is_none())
        .and_then(|l| caption(l.game()?, l.tick));
    let Some(text) = text else {
        panel.display = Display::None;
        return;
    };
    panel.display = Display::Flex;
    let color = scene::color(if text == "ROUND START" {
        hud_style::ACCENT_NORMAL
    } else {
        hud_style::WARN_AMBER
    });
    if label.0.0 != text {
        label.0.0 = text;
    }
    label.1.0 = color;
}

/// Ticks on 3, 2 and 1, and a chime when the round unlocks.
pub fn sounds(
    link: Option<Res<net::Client>>,
    mut c: ResMut<Controls>,
    mut last: Local<Option<(u64, u64)>>,
) {
    let Some(link) = link.filter(|l| l.error.is_none()) else {
        return;
    };
    let Some(game) = link
        .game()
        .filter(|g| g.phase == Phase::Live && g.freeze > 0)
    else {
        *last = None;
        return;
    };
    let left = seconds_left(game, link.tick);
    let before = last.replace((game.freeze_until, left));
    let Some((_, previous)) = before.filter(|(until, _)| *until == game.freeze_until) else {
        return;
    };
    if left >= previous || left > 3 {
        return;
    }
    let now = c.elapsed;
    c.sounds.push(match left {
        0 => Sound {
            speed: 0.8,
            ..Sound::distant("hit-kill.ogg", now, 0., 0.9)
        },
        _ => Sound {
            speed: 1.8,
            ..Sound::distant("hit.ogg", now, 0., 0.5)
        },
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_countdown_reads_whole_seconds_then_tenths_then_round_start() {
        let game = Match {
            phase: Phase::Live,
            freeze: 10,
            freeze_until: 1000,
            ..default()
        };
        assert_eq!(caption(game, 1000 - 640).unwrap(), "ROUND STARTS IN 10");
        assert_eq!(caption(game, 1000 - 200).unwrap(), "ROUND STARTS IN 4");
        assert_eq!(caption(game, 1000 - 154).unwrap(), "2.4");
        assert_eq!(caption(game, 999).unwrap(), "0.0");
        assert_eq!(caption(game, 1000).unwrap(), "ROUND START");
        assert_eq!(caption(game, 1000 + 95).unwrap(), "ROUND START");
        assert_eq!(caption(game, 1000 + 96), None);
        assert_eq!(seconds_left(game, 1000 - 129), 3);
        assert_eq!(seconds_left(game, 1000 - 128), 2);
        assert_eq!(seconds_left(game, 1000), 0);
        let off = Match { freeze: 0, ..game };
        assert_eq!(caption(off, 1000), None);
        let waiting = Match {
            phase: Phase::Countdown,
            ..game
        };
        assert_eq!(caption(waiting, 900), None);
    }
}
