//! Main menu shown when the client starts without a server (#339): Join Game
//! opens the server browser, Shooting Range drops into the offline range,
//! Replays opens the recordings list (F10), Settings opens the F1 panel and
//! Quit closes the game. Leaving the browser, the recordings or the settings
//! returns here until a match, the range or a recording starts.

use super::*;
use bevy::app::AppExit;

#[derive(Resource, Default)]
pub(super) struct MainMenu {
    /// The menu is up: the root shows unless a submenu covers it.
    pub open: bool,
}

#[derive(Component)]
pub(super) struct MenuPanel;

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Choice {
    Join,
    Range,
    Replays,
    Settings,
    Quit,
}

impl Choice {
    const ALL: [Self; 5] = [
        Self::Join,
        Self::Range,
        Self::Replays,
        Self::Settings,
        Self::Quit,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Join => "JOIN GAME",
            Self::Range => "SHOOTING RANGE",
            Self::Replays => "REPLAYS",
            Self::Settings => "SETTINGS",
            Self::Quit => "QUIT",
        }
    }
}

const ACCENT: Color = Color::srgb(1., 0.68, 0.33);
const BUTTON: Color = Color::srgba(0.10, 0.14, 0.13, 0.92);
const HOVERED: Color = Color::srgba(0.20, 0.27, 0.24, 0.96);
const PRESSED: Color = Color::srgb(1., 0.68, 0.33);

pub(super) fn setup(mut commands: Commands) {
    commands
        .spawn((
            MenuPanel,
            GlobalZIndex(25),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.01, 0.02, 0.018, 0.55)),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: px(380),
                    max_width: percent(90),
                    padding: UiRect::all(px(28)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(12),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.062, 0.085, 0.082)),
                hud_style::panel_outline(hud_style::BORDER_NORMAL),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new("///  FIRST CONTACT"),
                    TextFont {
                        font_size: 24.,
                        ..default()
                    },
                    TextColor(ACCENT),
                ));
                card.spawn((
                    Text::new(format!("v{}", crate::version())),
                    TextFont {
                        font_size: 13.,
                        ..default()
                    },
                    TextColor(scene::color(hud_style::TEXT_SECONDARY)),
                    Node {
                        margin: UiRect::bottom(px(8)),
                        ..default()
                    },
                ));
                for choice in Choice::ALL {
                    card.spawn((
                        choice,
                        Button,
                        Node {
                            padding: UiRect::axes(px(18), px(12)),
                            ..default()
                        },
                        BackgroundColor(BUTTON),
                        hud_style::panel_outline(hud_style::BORDER_NORMAL),
                    ))
                    .with_children(|button| {
                        button.spawn((
                            Text::new(choice.label()),
                            TextFont {
                                font_size: 17.,
                                ..default()
                            },
                            TextColor(scene::color(hud_style::TEXT_PRIMARY)),
                        ));
                    });
                }
            });
        });
}

/// The button colour for its pointer state.
fn shade(interaction: Interaction) -> Color {
    match interaction {
        Interaction::Pressed => PRESSED,
        Interaction::Hovered => HOVERED,
        Interaction::None => BUTTON,
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update(
    mut menu: ResMut<MainMenu>,
    mut browser: ResMut<browser::Browser>,
    mut prefs: ResMut<settings::Settings>,
    (mut theater, watch): (ResMut<theater::Theater>, Res<watch::Watch>),
    link: Option<Res<net::Client>>,
    mut panel: Single<&mut Node, With<MenuPanel>>,
    mut buttons: Query<(&Choice, &Interaction, &mut BackgroundColor), Changed<Interaction>>,
    mut c: ResMut<Controls>,
    mut cursor: Single<&mut CursorOptions>,
    mut exit: MessageWriter<AppExit>,
) {
    // A joined match or a recording being watched replaces the menu.
    if link.is_some() || watch.open {
        menu.open = false;
    }
    let root = menu.open && !browser.open && !prefs.open && !theater.open;
    let display = if root { Display::Flex } else { Display::None };
    if panel.display != display {
        panel.display = display;
    }
    if !menu.open {
        return;
    }
    c.active = false;
    c.fire = false;
    c.held = false;
    c.aim.block();
    cursor.visible = true;
    cursor.grab_mode = CursorGrabMode::None;
    for (choice, interaction, mut color) in &mut buttons {
        color.0 = shade(*interaction);
        if !root || *interaction != Interaction::Pressed {
            continue;
        }
        match choice {
            Choice::Join => browser.refresh(),
            Choice::Range => menu.open = false,
            Choice::Replays => theater.show(settings::replays_dir()),
            Choice::Settings => prefs.open = true,
            Choice::Quit => {
                exit.write(AppExit::Success);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.add_message::<AppExit>()
            .insert_resource(MainMenu { open: true })
            .insert_resource(browser::Browser::new(false, 0))
            .insert_resource(settings::Settings::default())
            .init_resource::<theater::Theater>()
            .init_resource::<watch::Watch>()
            .init_resource::<Controls>()
            .add_systems(
                Startup,
                (setup, |mut commands: Commands| {
                    commands.spawn(CursorOptions::default());
                }),
            )
            .add_systems(Update, update);
        app.update();
        app
    }

    fn press(app: &mut App, choice: Choice) {
        let world = app.world_mut();
        let mut buttons = world.query::<(&Choice, &mut Interaction)>();
        for (c, mut interaction) in buttons.iter_mut(world) {
            *interaction = if *c == choice {
                Interaction::Pressed
            } else {
                Interaction::None
            };
        }
        app.update();
        let world = app.world_mut();
        for (_, mut interaction) in world.query::<(&Choice, &mut Interaction)>().iter_mut(world) {
            *interaction = Interaction::None;
        }
    }

    fn shown(app: &mut App) -> bool {
        let world = app.world_mut();
        world
            .query_filtered::<&Node, With<MenuPanel>>()
            .single(world)
            .unwrap()
            .display
            == Display::Flex
    }

    #[test]
    fn submenus_return_to_the_root_and_the_range_closes_the_menu() {
        let mut app = app();
        assert!(shown(&mut app), "the menu is up at launch");
        assert!(
            app.world_mut()
                .query::<&CursorOptions>()
                .single(app.world())
                .unwrap()
                .visible,
            "the cursor is free"
        );

        press(&mut app, Choice::Join);
        app.update();
        assert!(app.world().resource::<browser::Browser>().open);
        assert!(!shown(&mut app), "the browser covers the menu");
        app.world_mut().resource_mut::<browser::Browser>().open = false;
        app.update();
        assert!(shown(&mut app), "closing the browser returns to the menu");

        press(&mut app, Choice::Settings);
        app.update();
        assert!(app.world().resource::<settings::Settings>().open);
        assert!(!shown(&mut app));
        app.world_mut().resource_mut::<settings::Settings>().open = false;
        app.update();
        assert!(shown(&mut app), "closing the settings returns to the menu");

        press(&mut app, Choice::Replays);
        app.update();
        assert!(app.world().resource::<theater::Theater>().open);
        assert!(!shown(&mut app), "the recordings cover the menu");
        app.world_mut().resource_mut::<theater::Theater>().open = false;
        app.update();
        assert!(
            shown(&mut app),
            "closing the recordings returns to the menu"
        );

        app.world_mut().resource_mut::<watch::Watch>().open = true;
        app.update();
        assert!(
            !app.world().resource::<MainMenu>().open,
            "watching closes it"
        );
        app.world_mut().resource_mut::<watch::Watch>().open = false;
        app.world_mut().resource_mut::<MainMenu>().open = true;
        app.update();

        press(&mut app, Choice::Range);
        app.update();
        assert!(!app.world().resource::<MainMenu>().open);
        assert!(!shown(&mut app));
    }

    #[test]
    fn quit_exits_cleanly() {
        let mut app = app();
        press(&mut app, Choice::Quit);
        assert_eq!(app.should_exit(), Some(AppExit::Success));
    }

    #[test]
    fn hover_and_press_change_the_button() {
        assert_ne!(shade(Interaction::Hovered), shade(Interaction::None));
        assert_ne!(shade(Interaction::Pressed), shade(Interaction::Hovered));
    }
}
