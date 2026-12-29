//! A vertical list of choices with a scroll bar: an arrow at each end and a
//! thumb between them. The admin panel and HOST GAME share it.
use super::hud_style;
use crate::client::hud_style::Button;
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::picking::Pickable;
use bevy::prelude::*;

/// Rows a list shows at once; more scroll.
pub(super) const ROWS: usize = 10;
const ROW: f32 = 24.;
const HEIGHT: f32 = ROWS as f32 * ROW;
const BAR: f32 = 20.;
const TRACK: f32 = HEIGHT - 2. * BAR;
/// Seconds an arrow is held before it repeats, and between repeats.
const HOLD: f32 = 0.35;
const REPEAT: f32 = 0.08;

/// The part of a list that shows rows. Its children are the rows.
#[derive(Component)]
pub(super) struct Viewport;
/// A scroll bar's arrow: which list it moves, and by how many rows.
#[derive(Component)]
pub(super) struct Arrow(Entity, f32);
#[derive(Component)]
pub(super) struct Thumb(Entity);

/// One line of an arrow's drawn triangle: the game's font has no arrows.
#[derive(Component)]
pub(super) struct Ink;

/// A row, to spawn with the panel's own action.
pub(super) fn item(text: &str) -> impl Bundle {
    (
        Button,
        Node {
            height: px(ROW),
            flex_shrink: 0.,
            align_items: AlignItems::Center,
            padding: UiRect::horizontal(px(8)),
            border: UiRect::bottom(px(1.)),
            ..default()
        },
        BackgroundColor(hud_style::MENU_BUTTON),
        BorderColor::all(Color::srgba(0., 0., 0., 0.5)),
        children![super::server_controls::label(
            text,
            12.,
            hud_style::MENU_TEXT
        )],
    )
}

/// Spawns a list. `tag` marks the entity whose children are the rows.
pub(super) fn list(
    parent: &mut ChildSpawnerCommands,
    tag: impl Bundle,
    rows: impl FnOnce(&mut ChildSpawnerCommands),
) {
    parent
        .spawn((
            Node {
                height: px(HEIGHT + 2.),
                border: UiRect::all(px(1.)),
                ..default()
            },
            BackgroundColor(Color::srgba(0., 0., 0., 0.35)),
            BorderColor::all(hud_style::BORDER_NORMAL),
        ))
        .with_children(|frame| {
            let viewport = frame
                .spawn((
                    tag,
                    Viewport,
                    hud_style::Hovered::default(),
                    Pickable::default(),
                    ScrollPosition::default(),
                    Node {
                        flex_direction: FlexDirection::Column,
                        flex_grow: 1.,
                        min_width: px(0),
                        height: px(HEIGHT),
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                ))
                .with_children(rows)
                .id();
            frame
                .spawn(Node {
                    width: px(BAR),
                    flex_shrink: 0.,
                    flex_direction: FlexDirection::Column,
                    ..default()
                })
                .with_children(|bar| {
                    bar.spawn(arrow(viewport, -1.));
                    bar.spawn((
                        Node {
                            height: px(TRACK),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0., 0., 0., 0.45)),
                    ))
                    .with_children(|track| {
                        track.spawn((
                            Thumb(viewport),
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(3),
                                width: px(BAR - 6.),
                                height: px(TRACK),
                                ..default()
                            },
                            BackgroundColor(hud_style::BORDER_NORMAL),
                        ));
                    });
                    bar.spawn(arrow(viewport, 1.));
                });
        });
}

fn arrow(viewport: Entity, by: f32) -> impl Bundle {
    let line = |width: f32| {
        (
            Ink,
            Node {
                width: px(width),
                height: px(2),
                ..default()
            },
            BackgroundColor(hud_style::MENU_TEXT),
        )
    };
    (
        Button,
        Arrow(viewport, by),
        Node {
            height: px(BAR),
            flex_direction: if by < 0. {
                FlexDirection::Column
            } else {
                FlexDirection::ColumnReverse
            },
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(hud_style::MENU_BUTTON),
        children![line(2.), line(5.), line(8.), line(11.)],
    )
}

/// The offset `lines` rows further down, kept inside a list of `rows`.
fn moved(offset: f32, lines: f32, rows: usize) -> f32 {
    let last = rows.saturating_sub(ROWS) as f32 * ROW;
    (offset + lines * ROW).clamp(0., last)
}

/// Where the thumb sits in its track, and how tall it is.
fn thumb(offset: f32, rows: usize) -> (f32, f32) {
    let height = TRACK * ROWS as f32 / rows.max(ROWS) as f32;
    let last = rows.saturating_sub(ROWS) as f32 * ROW;
    let share = if last > 0. { offset / last } else { 0. };
    (share * (TRACK - height), height)
}

/// Moves lists by their arrows and the mouse wheel, and shows how far.
#[allow(clippy::type_complexity)]
pub(super) fn scroll(
    time: Res<Time>,
    mut wheel: MessageReader<MouseWheel>,
    mut arrows: Query<
        (
            &Arrow,
            hud_style::PointerState,
            &mut BackgroundColor,
            &Children,
        ),
        Without<Ink>,
    >,
    mut views: Query<(&mut ScrollPosition, &hud_style::Hovered, Option<&Children>), With<Viewport>>,
    mut thumbs: Query<(&Thumb, &mut Node)>,
    mut inks: Query<&mut BackgroundColor, With<Ink>>,
    mut held: Local<f32>,
) {
    let count = |rows: Option<&Children>| rows.map_or(0, |rows| rows.len());
    let turned: f32 = wheel
        .read()
        .map(|w| match w.unit {
            MouseScrollUnit::Line => -w.y,
            MouseScrollUnit::Pixel => -w.y / ROW,
        })
        .sum();
    if turned != 0. {
        for (mut at, over, rows) in &mut views {
            if over.get() {
                at.0.y = moved(at.0.y, turned, count(rows));
            }
        }
    }
    let mut any = false;
    for (Arrow(view, by), pointer, mut color, lines_drawn) in &mut arrows {
        let Ok((mut at, _, rows)) = views.get_mut(*view) else {
            continue;
        };
        let mut lines = 0.;
        if pointer.just_pressed() {
            *held = 0.;
            lines = 1.;
            any = true;
        } else if pointer.pressed() {
            any = true;
            *held += time.delta_secs();
            if *held > HOLD {
                *held -= REPEAT;
                lines = 1.;
            }
        }
        let to = moved(at.0.y, by * lines, count(rows));
        if at.0.y != to {
            at.0.y = to;
        }
        // An arrow with nowhere to go is dim.
        let live = moved(to, *by, count(rows)) != to;
        let shade = if live && pointer.hovered() {
            Color::srgba(0.20, 0.27, 0.24, 0.96)
        } else {
            hud_style::MENU_BUTTON
        };
        color.set_if_neq(BackgroundColor(shade));
        for child in lines_drawn {
            if let Ok(mut color) = inks.get_mut(*child) {
                let ink = hud_style::MENU_TEXT.with_alpha(if live { 1. } else { 0.3 });
                color.set_if_neq(BackgroundColor(ink));
            }
        }
    }
    if !any {
        *held = 0.;
    }
    for (Thumb(view), mut node) in &mut thumbs {
        if let Ok((at, _, rows)) = views.get(*view) {
            let (top, height) = thumb(at.0.y, count(rows));
            if (node.top, node.height) != (px(top), px(height)) {
                (node.top, node.height) = (px(top), px(height));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_scroll_only_past_ten_rows_and_stop_at_both_ends() {
        assert_eq!(moved(0., 1., ROWS), 0., "ten rows all show");
        assert_eq!(moved(0., 1., 13), ROW);
        assert_eq!(moved(ROW, -5., 13), 0.);
        assert_eq!(moved(0., 50., 13), 3. * ROW);
        assert_eq!(thumb(0., 5), (0., TRACK), "nothing to scroll fills the bar");
        let (top, height) = thumb(moved(0., 50., 20), 20);
        assert_eq!((top, height), (TRACK / 2., TRACK / 2.));
    }

    #[test]
    fn an_arrow_moves_its_own_list() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .add_message::<MouseWheel>()
            .add_systems(Startup, |mut commands: Commands| {
                for rows in [12, 12] {
                    commands.spawn(Node::default()).with_children(|parent| {
                        list(parent, (), |list| {
                            for i in 0..rows {
                                list.spawn(item(&i.to_string()));
                            }
                        });
                    });
                }
            })
            .add_systems(Update, scroll);
        app.update();
        let world = app.world_mut();
        let mut arrows = world.query::<(Entity, &Arrow)>();
        let (down, view) = arrows
            .iter(world)
            .find(|(_, a)| a.1 > 0.)
            .map(|(e, a)| (e, a.0))
            .unwrap();
        world.entity_mut(down).insert(hud_style::Pressed);
        app.update();
        app.update();
        let world = app.world_mut();
        let mut views = world.query::<(Entity, &ScrollPosition)>();
        for (entity, at) in views.iter(world) {
            assert_eq!(at.0.y, if entity == view { ROW } else { 0. });
        }
    }
}
