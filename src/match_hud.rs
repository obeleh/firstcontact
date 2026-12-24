//! Team match banner: team scores, living players, and the phase clock at the
//! top centre. A timed deathmatch shows only its clock (#360); an untimed
//! one hides the banner.

use super::{hud_style, scene};
use crate::net::{self, Match, Phase, Score, Team};
use bevy::prelude::*;

pub const GOLD: u32 = 0xffc14c;
pub const BLUE: u32 = 0x5aa8ff;

pub fn team_color(team: Team) -> Color {
    scene::color(match team {
        Team::Gold => GOLD,
        Team::Blue => BLUE,
    })
}

#[derive(Component)]
pub(super) struct Banner;

/// The spans in order: gold score, separator, blue score, living players, status line.
#[derive(Component)]
pub(super) struct Part(usize);

pub(super) fn setup(mut commands: Commands) {
    let font = |size: f32| TextFont {
        font_size: size,
        ..default()
    };
    commands
        .spawn((
            Banner,
            Node {
                position_type: PositionType::Absolute,
                top: px(hud_style::MARGIN),
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|row| {
            row.spawn((
                Node {
                    padding: UiRect::axes(px(hud_style::PAD_X), px(hud_style::PAD_Y)),
                    ..default()
                },
                BackgroundColor(hud_style::PANEL_BG_SUBTLE),
                hud_style::panel_outline(hud_style::BORDER_NORMAL),
            ))
            .with_children(|panel| {
                panel
                    .spawn((
                        Text::default(),
                        font(13.),
                        TextLayout::new_with_justify(Justify::Center),
                    ))
                    .with_children(|text| {
                        let parts = [
                            (team_color(Team::Gold), 22.),
                            (scene::color(hud_style::TEXT_MUTED), 22.),
                            (team_color(Team::Blue), 22.),
                            (scene::color(hud_style::TEXT_PRIMARY), 13.),
                            (scene::color(hud_style::TEXT_PRIMARY), 13.),
                        ];
                        for (i, (color, size)) in parts.into_iter().enumerate() {
                            text.spawn((
                                Part(i),
                                TextSpan::default(),
                                font(size),
                                TextColor(color),
                            ));
                        }
                    });
            });
        });
}

fn clock(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// The banner of a timed deathmatch.
pub fn deathmatch_status(seconds: u32) -> String {
    format!("DEATHMATCH  |  {} left", clock(seconds))
}

/// The line under the score.
pub fn status(game: Match, mine: Option<Team>) -> String {
    let side = mine.map_or(String::new(), |t| format!("  |  you are {}", t.name()));
    match game.phase {
        Phase::Warmup => {
            format!("WARMUP  |  waiting for both teams{side}  |  /team gold or /team blue")
        }
        Phase::Countdown => format!("Match starts in {}{side}", clock(game.seconds)),
        Phase::Live => format!("{}  |  first to {}{side}", clock(game.seconds), game.limit),
        Phase::Over(winner) => format!(
            "{}  |  next match soon",
            winner.map_or("DRAW".into(), |t| format!("{} WINS", t.name()))
        ),
    }
}

fn living_players(scores: &[Score]) -> [usize; 2] {
    let mut counts = [0; 2];
    for player in scores.iter().filter(|player| player.alive) {
        if let Some(team) = player.team {
            counts[team.index()] += 1;
        }
    }
    counts
}

/// Centre the banner, but keep it clear of the kill feed and chat panel,
/// which may take the right 42% of a narrow window.
fn banner_left(window: f32, banner: f32) -> f32 {
    ((window - banner) / 2.)
        .min(window * 0.58 - hud_style::MARGIN - 12. - banner)
        .max(hud_style::MARGIN)
}

pub(super) fn update(
    link: Option<Res<net::Client>>,
    window: Query<&Window>,
    mut banner: Query<(&mut Node, &ComputedNode), With<Banner>>,
    mut parts: Query<(&Part, &mut TextSpan)>,
) {
    let Ok((mut node, size)) = banner.single_mut() else {
        return;
    };
    if let Ok(window) = window.single() {
        let width = size.size().x * size.inverse_scale_factor();
        let left = px(banner_left(window.width(), width));
        if node.left != left {
            node.left = left;
        }
    }
    let link = link
        .as_ref()
        .filter(|l| l.error.is_none() && !l.retrying() && l.id != 0);
    let game = link.and_then(|l| Some((l.game()?, l.team(l.id), living_players(l.scores()))));
    let deathmatch = link.and_then(|l| l.deathmatch_clock());
    let display = if game.is_some() || deathmatch.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != display {
        node.display = display;
    }
    let Some((game, mine, [gold_alive, blue_alive])) = game else {
        if let Some(seconds) = deathmatch {
            for (part, mut span) in &mut parts {
                let text = if part.0 == 4 {
                    deathmatch_status(seconds)
                } else {
                    String::new()
                };
                if span.0 != text {
                    span.0 = text;
                }
            }
        }
        return;
    };
    let [gold, blue] = game.score;
    for (part, mut span) in &mut parts {
        let text = match part.0 {
            0 => format!("GOLD {gold}"),
            1 => "  :  ".into(),
            2 => format!("{blue} BLUE"),
            3 => format!("\nGOLD {gold_alive} alive  |  BLUE {blue_alive} alive"),
            _ => format!("\n{}", status(game, mine)),
        };
        if span.0 != text {
            span.0 = text;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn living_players_follow_the_server_roster() {
        let player = |id, team, alive, bot| Score {
            id,
            name: String::new(),
            bot,
            alive,
            kills: 0,
            deaths: 0,
            team,
            ..default()
        };
        let mut scores = vec![
            player(1, Some(Team::Gold), true, false),
            player(2, Some(Team::Blue), true, true),
            player(3, None, true, false),
        ];
        assert_eq!(living_players(&scores), [1, 1]);
        scores[0].alive = false;
        assert_eq!(living_players(&scores), [0, 1]);
        scores[0].alive = true;
        scores.remove(1);
        scores.push(player(4, Some(Team::Gold), true, false));
        assert_eq!(living_players(&scores), [2, 0]);
        assert_eq!(living_players(&[]), [0, 0]);
    }

    #[test]
    fn the_status_line_follows_the_match() {
        let mut game = Match {
            limit: 30,
            ..default()
        };
        assert!(status(game, Some(Team::Gold)).contains("waiting for both teams"));
        game.phase = Phase::Countdown;
        game.seconds = 12;
        assert_eq!(
            status(game, Some(Team::Blue)),
            "Match starts in 0:12  |  you are BLUE"
        );
        assert_eq!(banner_left(3000., 300.), 1350.);
        assert!(banner_left(1280., 300.) + 300. < 1280. * 0.58 - 16.);
        game.phase = Phase::Live;
        game.seconds = 451;
        assert_eq!(status(game, None), "7:31  |  first to 30");
        game.phase = Phase::Over(Some(Team::Gold));
        assert!(status(game, None).starts_with("GOLD WINS"));
        game.phase = Phase::Over(None);
        assert!(status(game, None).starts_with("DRAW"));
        assert_eq!(deathmatch_status(599), "DEATHMATCH  |  9:59 left");
    }
}
