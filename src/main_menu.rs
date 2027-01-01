//! Main menu shown when the client starts without a server (#339): Join Game
//! opens the server browser, Host Game sets up a server, Shooting Range drops into the offline range,
//! Replays opens the recordings list, Settings opens the settings panel and
//! Quit closes the game. Leaving the browser, the recordings or the settings
//! returns here until a match, the range or a recording starts.

use super::*;
use crate::client::hud_style::{Button, PointerState, Pressed};
use bevy::app::AppExit;
use bevy::render::view::ColorGrading;

/// A preview must not make a missing optional map prevent startup.
pub(super) fn preview(seed: u64) -> (Range, Player) {
    // The converted Castle does not hold up as a backdrop.
    let levels = [Level::Range, Level::Embassy];
    let level = levels[seed as usize % levels.len()];
    if let Ok(world) = maps::load(level) {
        return (world, level.spawn(0));
    }
    (Level::Range.build(), Level::Range.spawn(0))
}

/// Suppress gameplay UI after HUD writers run. Keep the world image and
/// every menu destination interactive, including while a submenu is open.
#[allow(clippy::type_complexity)]
pub(super) fn hide_hud(
    menu: Res<MainMenu>,
    mut roots: Query<
        (Entity, &mut Visibility),
        (
            With<Node>,
            Without<ChildOf>,
            Without<night_vision::WorldViewport>,
            Without<MenuPanel>,
            Without<NotesPanel>,
            Without<browser::ServerPanel>,
            Without<settings::Root>,
            Without<theater::Root>,
            Without<host::Root>,
            Without<super::loading_screen::Root>,
            Without<super::loading_screen::Veil>,
        ),
    >,
    mut hidden: Local<Vec<Entity>>,
) {
    if menu.open {
        for (entity, mut visibility) in &mut roots {
            if *visibility == Visibility::Inherited {
                *visibility = Visibility::Hidden;
                if !hidden.contains(&entity) {
                    hidden.push(entity);
                }
            }
        }
    } else {
        for entity in hidden.drain(..) {
            if let Ok((_, mut visibility)) = roots.get_mut(entity) {
                visibility.set_if_neq(Visibility::Inherited);
            }
        }
    }
}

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
    Host,
    Range,
    Replays,
    Settings,
    Changelog,
    Quit,
}

impl Choice {
    const ALL: [Self; 7] = [
        Self::Join,
        Self::Host,
        Self::Range,
        Self::Replays,
        Self::Settings,
        Self::Changelog,
        Self::Quit,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Join => "JOIN GAME",
            Self::Host => "HOST GAME",
            Self::Range => "SHOOTING RANGE",
            Self::Replays => "REPLAYS",
            Self::Settings => "SETTINGS",
            Self::Changelog => "CHANGELOG",
            Self::Quit => "QUIT",
        }
    }
}

const ACCENT: Color = Color::srgb(1., 0.68, 0.33);
const BUTTON: Color = Color::srgba(0.10, 0.14, 0.13, 0.92);
const HOVERED: Color = Color::srgba(0.20, 0.27, 0.24, 0.96);
const PRESSED: Color = Color::srgb(1., 0.68, 0.33);

#[derive(Component)]
pub(super) struct NotesPanel;

#[derive(Component, Clone, Copy)]
pub(super) enum Page {
    Newer,
    Older,
    Back,
}

#[derive(Component, Default)]
pub(super) struct Notes {
    pages: Vec<String>,
    current: Option<usize>,
}

impl Notes {
    fn open(&mut self) {
        if self.pages.is_empty() {
            let history = settings::game_root()
                .and_then(|root| std::fs::read_to_string(root.join("assets/changelog.txt")).ok())
                .unwrap_or_default();
            let lines: Vec<_> = history.lines().filter(|s| !s.trim().is_empty()).collect();
            self.pages = lines
                .chunks(4)
                .enumerate()
                .map(|(i, group)| {
                    format!(
                        "CHANGELOG   /   {} of {}\n\n{}",
                        i + 1,
                        lines.len().div_ceil(4),
                        group.join("\n\n")
                    )
                })
                .collect();
            if self.pages.is_empty() {
                self.pages
                    .push("CHANGELOG\n\nThis build has no bundled release notes.".into());
            }
        }
        self.current = Some(0);
    }
}

pub(super) fn setup(mut commands: Commands) {
    card(
        &mut commands,
        (NotesPanel, GlobalZIndex(26)),
        Some(Subtitle::History),
        &[
            (Page::Older, "OLDER"),
            (Page::Newer, "NEWER"),
            (Page::Back, "BACK   /   ESC"),
        ],
    );
    let buttons = Choice::ALL.map(|choice| (choice, choice.label()));
    card(
        &mut commands,
        (MenuPanel, GlobalZIndex(25)),
        Some(Subtitle::Version),
        &buttons,
    );
}

pub(super) enum Subtitle {
    Version,
    History,
}

/// A hidden full-window panel tagged with `panel`, with a card in the
/// middle that holds the title, an optional subtitle and one button per
/// `(tag, label)`. The main menu and the Escape menu (#418) share it.
pub(super) fn card<C: Component + Copy>(
    commands: &mut Commands,
    panel: impl Bundle,
    subtitle: Option<Subtitle>,
    buttons: &[(C, &'static str)],
) {
    commands
        .spawn((
            panel,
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
                    width: px(if matches!(subtitle, Some(Subtitle::History)) {
                        680
                    } else {
                        380
                    }),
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
                        font_size: FontSize::Px(24.),
                        ..default()
                    },
                    TextColor(ACCENT),
                ));
                if let Some(subtitle) = subtitle {
                    let notes = matches!(subtitle, Subtitle::History);
                    let mut line = card.spawn((
                        Text::new(if notes {
                            String::new()
                        } else {
                            format!("v{}", crate::version())
                        }),
                        TextFont {
                            font_size: FontSize::Px(13.),
                            ..default()
                        },
                        TextColor(scene::color(hud_style::TEXT_SECONDARY)),
                        Node {
                            margin: UiRect::bottom(px(8)),
                            ..default()
                        },
                    ));
                    if notes {
                        line.insert(Notes::default());
                    }
                }
                for &(tag, label) in buttons {
                    card.spawn((
                        tag,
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
                            Text::new(label),
                            TextFont {
                                font_size: FontSize::Px(17.),
                                ..default()
                            },
                            TextColor(scene::color(hud_style::TEXT_PRIMARY)),
                        ));
                    });
                }
            });
        });
}

/// A menu button query: the choice, its pointer state and its fill.
pub(super) type Buttons<'w, 's, C> = Query<
    'w,
    's,
    (
        Entity,
        &'static C,
        PointerState,
        &'static mut BackgroundColor,
    ),
    (),
>;

/// Puts a panel's buttons back to rest when it is shown or hidden. A
/// hidden button keeps its last state, such as Pressed for the choice that
/// closed the panel: the release lands on whatever the pointer is over by
/// then, so the button would show it again when the panel returns.
pub(super) fn unpress<C: Component>(commands: &mut Commands, buttons: &mut Buttons<C>) {
    for (entity, _, state, mut color) in buttons {
        if state.pressed() {
            commands.entity(entity).remove::<Pressed>();
        }
        color.0 = BUTTON;
    }
}

/// The button colour for its pointer state.
pub(super) fn shade(pressed: bool, hovered: bool) -> Color {
    if pressed {
        PRESSED
    } else if hovered {
        HOVERED
    } else {
        BUTTON
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update(
    mut menu: ResMut<MainMenu>,
    mut commands: Commands,
    mut browser: ResMut<browser::Browser>,
    mut prefs: ResMut<settings::Settings>,
    (mut theater, watch, mut hosting): (
        ResMut<theater::Theater>,
        Res<watch::Watch>,
        ResMut<host::HostMenu>,
    ),
    link: Option<Res<net::Client>>,
    mut panel: Single<&mut Node, With<MenuPanel>>,
    mut notes_panel: Single<&mut Node, (With<NotesPanel>, Without<MenuPanel>)>,
    mut notes_line: Single<(&mut Notes, &mut Text)>,
    mut pages: Query<(Entity, &Page, PointerState, &mut BackgroundColor), Without<Choice>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut buttons: Buttons<Choice>,
    mut c: ResMut<Controls>,
    mut cursor: Single<&mut CursorOptions>,
    mut exit: MessageWriter<AppExit>,
) {
    // A joined match or a recording being watched replaces the menu.
    if link.is_some() || watch.open {
        menu.open = false;
    }
    let available = menu.open && !browser.open && !prefs.open && !theater.open && !hosting.open;
    let (notes, text) = &mut *notes_line;
    if !available {
        notes.current = None;
    }

    if let Some(page) = notes.current {
        for (_, action, state, mut color) in &mut pages {
            color.set_if_neq(BackgroundColor(shade(state.pressed(), state.hovered())));
            if state.just_pressed() {
                notes.current = match action {
                    Page::Older => Some((page + 1).min(notes.pages.len() - 1)),
                    Page::Newer => Some(page.saturating_sub(1)),
                    Page::Back => None,
                };
            }
        }
        if keys.is_some_and(|k| k.just_pressed(KeyCode::Escape)) {
            notes.current = None;
        }
        if let Some(index) = notes.current
            && text.0 != notes.pages[index]
        {
            text.0.clone_from(&notes.pages[index]);
        }
    }
    let display = if notes.current.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if notes_panel.display != display {
        notes_panel.display = display;
        for (entity, _, state, mut color) in &mut pages {
            if state.pressed() {
                commands.entity(entity).remove::<Pressed>();
            }
            color.0 = BUTTON;
        }
    }

    let root = available && notes.current.is_none();
    let display = if root { Display::Flex } else { Display::None };
    let reset = panel.display != display;
    if reset {
        panel.display = display;
        unpress(&mut commands, &mut buttons);
    }
    if !menu.open {
        return;
    }
    c.active = false;
    c.fire = false;
    c.held = false;
    c.aim.block();
    super::release_cursor(&mut cursor);
    for (_, choice, state, mut color) in &mut buttons {
        // A reset button still holds Pressed until the commands apply.
        if reset {
            continue;
        }
        color.set_if_neq(BackgroundColor(shade(state.pressed(), state.hovered())));
        if !root || !state.just_pressed() {
            continue;
        }
        match choice {
            Choice::Join => browser.refresh(),
            Choice::Host => hosting.show(),
            Choice::Range => {
                commands.insert_resource(Level::Range.build());
                commands.insert_resource(Level::Range.spawn(0));
                commands.queue(|world: &mut World| {
                    if let Some(mut range) =
                        world.get_resource_mut::<super::server_controls::Offline>()
                    {
                        range.restart();
                    }
                });
                menu.open = false;
            }
            Choice::Replays => theater.show(settings::replays_dir()),
            Choice::Changelog => notes.open(),
            Choice::Settings => prefs.open = true,
            Choice::Quit => {
                exit.write(AppExit::Success);
            }
        }
    }
}

/// Seconds for one circuit of the flythrough behind the menu.
const LAP: f32 = 120.;
/// How far out the flythrough circles from where the player stands, and
/// how far above their eyes.
const ORBIT: f32 = 24.;
const RISE: f32 = 6.;

/// The camera `t` seconds into the flythrough: a slow circle around
/// `pivot` that rises and dips, looking at a point just below it. A wall
/// between the pivot and the circle pulls the camera in front of the wall.
fn flythrough(map: &Range, pivot: Vec3, t: f32) -> Transform {
    let turn = t / LAP * std::f32::consts::TAU;
    let arm = Quat::from_rotation_y(turn) * vec3(0., RISE + 1.5 * (2. * turn).sin(), ORBIT);
    let dir = arm.normalize();
    let reach = map
        .ray(pivot, dir, arm.length())
        .map_or(arm.length(), |h| (pivot.distance(h.point) - 0.5).max(0.5));
    Transform::from_translation(pivot + dir * reach).looking_at(pivot - Vec3::Y, Vec3::Y)
}

/// The first-person rifle and the reticle, which the flythrough hides.
type Rig = Or<(With<scene::Rifle>, With<scene::Reticle>)>;

/// Runs after the normal view is set. While the menu is up, the camera
/// flies around the selected map in black and white, with the rifle and the
/// reticle hidden. When the menu closes, colour comes back and the normal
/// view takes over again.
pub(super) fn backdrop(
    menu: Res<MainMenu>,
    p: Res<Player>,
    map: Res<Range>,
    time: Res<Time>,
    mut started: Local<Option<f32>>,
    mut camera: Single<(&mut Transform, &mut ColorGrading), With<Camera3d>>,
    mut rig: Query<&mut Visibility, Rig>,
) {
    let (view, grade) = &mut *camera;
    if !menu.open {
        if started.take().is_some() {
            grade.global.post_saturation = 1.;
        }
        return;
    }
    let start = *started.get_or_insert(time.elapsed_secs());
    grade.global.post_saturation = 0.;
    **view = flythrough(&map, p.eye(), time.elapsed_secs() - start);
    for mut visibility in &mut rig {
        visibility.set_if_neq(Visibility::Hidden);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_backdrop_is_black_and_white_without_the_rifle_until_the_menu_closes() {
        let mut app = App::new();
        app.insert_resource(MainMenu { open: true })
            .insert_resource(Player::default())
            .insert_resource(Range::default())
            .init_resource::<Time>()
            .add_systems(Update, backdrop);
        let camera = app
            .world_mut()
            .spawn((
                Camera3d::default(),
                ColorGrading::default(),
                Transform::default(),
            ))
            .id();
        let rifle = app
            .world_mut()
            .spawn((scene::Rifle, Visibility::Inherited))
            .id();
        app.update();
        let world = app.world();
        let grade = world.get::<ColorGrading>(camera).unwrap();
        assert_eq!(grade.global.post_saturation, 0.);
        assert_eq!(world.get::<Visibility>(rifle), Some(&Visibility::Hidden));
        let eye = world.resource::<Player>().eye();
        let at = world.get::<Transform>(camera).unwrap().translation;
        assert!((at - eye).xz().length() > ORBIT - 0.01, "{at} flies round");

        app.world_mut().resource_mut::<MainMenu>().open = false;
        app.update();
        let grade = app.world().get::<ColorGrading>(camera).unwrap();
        assert_eq!(grade.global.post_saturation, 1., "colour comes back");
    }

    #[test]
    fn the_flythrough_circles_above_the_player_and_stops_short_of_walls() {
        let pivot = vec3(0., 1.6, 0.);
        let open = Range::default();
        let mut bearings = vec![];
        for step in 0..12 {
            let view = flythrough(&open, pivot, step as f32 * LAP / 12.);
            let out = (view.translation - pivot).xz();
            assert!((out.length() - ORBIT).abs() < 0.01, "{out}");
            assert!(view.translation.y > pivot.y + RISE - 2., "{view:?}");
            let aim = (pivot - Vec3::Y - view.translation).normalize();
            assert!(view.forward().dot(aim) > 0.999, "it looks at the player");
            bearings.push(out.to_angle());
        }
        bearings.dedup_by(|a, b| (*a - *b).abs() < 0.1);
        assert_eq!(bearings.len(), 12, "it moves round the circle");

        let mut walled = Range::default();
        walled.block("wall", vec3(0., 4., 10.), vec3(40., 20., 1.), 0);
        let view = flythrough(&walled, pivot, 0.);
        assert!(view.translation.z < 9.5, "{view:?} stays on the near side");
        assert!(view.translation.z > 8., "{view:?} goes up to the wall");
    }

    #[test]
    fn preview_hides_gameplay_but_keeps_menu_and_restores_hud() {
        let mut app = App::new();
        app.insert_resource(MainMenu { open: true })
            .add_systems(Update, hide_hud);
        let hud = app.world_mut().spawn(Node::default()).id();
        let panel = app.world_mut().spawn((Node::default(), MenuPanel)).id();
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(hud),
            Some(&Visibility::Hidden)
        );
        assert_eq!(
            app.world().get::<Visibility>(panel),
            Some(&Visibility::Inherited)
        );
        app.world_mut().resource_mut::<MainMenu>().open = false;
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(hud),
            Some(&Visibility::Inherited)
        );
    }

    #[test]
    fn the_menu_leaves_the_loading_screen_over_the_world() {
        let mut app = App::new();
        app.insert_resource(MainMenu { open: true })
            .add_systems(Update, hide_hud);
        let screen = app
            .world_mut()
            .spawn((Node::default(), super::super::loading_screen::Root))
            .id();
        let veil = app
            .world_mut()
            .spawn((Node::default(), super::super::loading_screen::Veil))
            .id();
        app.update();
        for node in [screen, veil] {
            assert_eq!(
                app.world().get::<Visibility>(node),
                Some(&Visibility::Inherited)
            );
        }
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_message::<AppExit>()
            .insert_resource(MainMenu { open: true })
            .insert_resource(browser::Browser::new(false, 0))
            .insert_resource(settings::Settings::default())
            .init_resource::<theater::Theater>()
            .init_resource::<host::HostMenu>()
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
        let mut buttons = world.query::<(Entity, &Choice)>();
        let pressed: Vec<_> = buttons
            .iter(world)
            .filter(|(_, c)| **c == choice)
            .map(|(e, _)| e)
            .collect();
        for &entity in &pressed {
            world.entity_mut(entity).insert(Pressed);
        }
        app.update();
        for entity in pressed {
            app.world_mut().entity_mut(entity).remove::<Pressed>();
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
    fn a_reopened_menu_shows_no_button_still_pressed() {
        let mut app = app();
        let world = app.world_mut();
        let range = world
            .query::<(Entity, &Choice)>()
            .iter(world)
            .find(|(_, c)| **c == Choice::Range)
            .unwrap()
            .0;
        world.entity_mut(range).insert(Pressed);
        app.update();
        app.update();
        assert!(!shown(&mut app), "the range closed the menu");
        // Back from a match through the Escape menu (#418).
        app.world_mut().resource_mut::<MainMenu>().open = true;
        app.update();
        assert!(shown(&mut app));
        let world = app.world_mut();
        for (c, pressed, color) in world
            .query::<(&Choice, Has<Pressed>, &BackgroundColor)>()
            .iter(world)
        {
            assert!(!pressed, "{c:?}");
            assert_eq!(color.0, BUTTON, "{c:?}");
        }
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
    fn changelog_returns_to_menu_on_escape() {
        let mut app = app();
        press(&mut app, Choice::Changelog);
        app.update();
        assert!(!shown(&mut app));
        let world = app.world_mut();
        let text = world
            .query_filtered::<&Text, With<Notes>>()
            .single(world)
            .unwrap();
        assert!(text.0.starts_with("CHANGELOG"));
        let mut keys = ButtonInput::default();
        keys.press(KeyCode::Escape);
        app.insert_resource(keys);
        app.update();
        app.update();
        assert!(shown(&mut app));
    }

    #[test]
    fn quit_exits_cleanly() {
        let mut app = app();
        press(&mut app, Choice::Quit);
        assert_eq!(app.should_exit(), Some(AppExit::Success));
    }

    #[test]
    fn hover_and_press_change_the_button() {
        assert_ne!(shade(false, true), shade(false, false));
        assert_ne!(shade(true, true), shade(false, true));
    }
}
