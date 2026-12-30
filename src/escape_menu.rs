//! The Escape menu in a match or on the range (#418). Escape opens it and
//! frees the cursor. RESUME, or Escape again, closes it. SETTINGS and SERVER
//! BROWSER open their panels, which return here. MAIN MENU leaves the match
//! and opens the main menu (#339) over the offline range.

use super::*;

#[derive(Resource, Default)]
pub(super) struct EscapeMenu {
    pub open: bool,
}

#[derive(Component)]
pub(super) struct EscapePanel;

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Choice {
    Resume,
    Settings,
    ServerBrowser,
    MainMenu,
}

pub(super) fn setup(mut commands: Commands) {
    main_menu::card(
        &mut commands,
        (EscapePanel, GlobalZIndex(24)),
        None,
        &[
            (Choice::Resume, "RESUME"),
            (Choice::Settings, "SETTINGS"),
            (Choice::ServerBrowser, "SERVER BROWSER"),
            (Choice::MainMenu, "MAIN MENU"),
        ],
    );
}

/// The panels that take Escape for themselves. While one is open, Escape
/// closes it and leaves this menu alone, and this menu stays hidden.
type Busy<'w> = (
    ResMut<'w, browser::Browser>,
    ResMut<'w, settings::Settings>,
    Res<'w, server_controls::ServerControls>,
    Res<'w, level_editor::LevelEditor>,
    Res<'w, kit_menu::KitMenu>,
    Res<'w, theater::Theater>,
    Res<'w, watch::Watch>,
);

fn busy(panels: &Busy, menu: &main_menu::MainMenu, c: &Controls) -> bool {
    let (browser, prefs, admin, editor, kit, theater, watch) = panels;
    menu.open
        || browser.open
        || prefs.open
        || admin.open
        || editor.open
        || kit.open
        || theater.open
        || watch.open
        || c.feedback
        || c.draft.is_some()
        || c.console.is_some()
        || c.killcam
}

/// Runs first in the input chain, so it sees the other panels before
/// Escape closes them.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update(
    mut commands: Commands,
    mut state: ResMut<EscapeMenu>,
    mut menu: ResMut<main_menu::MainMenu>,
    mut lobby: ResMut<match_lobby::MatchLobby>,
    mut panels: Busy,
    link: Option<Res<net::Client>>,
    keys: Res<ButtonInput<KeyCode>>,
    (mut map, mut p, mut c): (ResMut<Range>, ResMut<Player>, ResMut<Controls>),
    mut flashes: ResMut<muzzle_flash::MuzzleFlashes>,
    mut panel: Single<&mut Node, With<EscapePanel>>,
    mut buttons: main_menu::Buttons<Choice>,
) {
    let busy = busy(&panels, &menu, &c);
    // Joined another server from the browser: play there, not in this menu.
    if link.is_some_and(|l| l.is_added()) {
        state.open = false;
    }
    if keys.just_pressed(KeyCode::Escape) && !busy {
        state.open = !state.open;
    }
    let shown = state.open && !busy;
    for (_, choice, pointer, mut color) in &mut buttons {
        let shade = main_menu::shade(pointer.pressed(), pointer.hovered());
        color.set_if_neq(BackgroundColor(shade));
        if !shown || !pointer.just_pressed() {
            continue;
        }
        match choice {
            // The menu waits behind these panels and is back when they close.
            Choice::Settings => panels.1.open = true,
            Choice::ServerBrowser => panels.0.refresh(),
            Choice::Resume | Choice::MainMenu => state.open = false,
        }
        if *choice == Choice::MainMenu {
            // Leave the server as the browser's Disconnect does, and put the
            // offline range back under the menu.
            commands.remove_resource::<net::Client>();
            commands.insert_resource(super::frag::Grenades::default());
            flashes.clear_all_remotes();
            flashes.clear_local();
            *c = default();
            *map = Level::Range.build();
            *p = Level::Range.spawn(0);
            lobby.open = false;
            menu.open = true;
        }
    }
    let display = if state.open && !busy {
        Display::Flex
    } else {
        Display::None
    };
    if panel.display != display {
        panel.display = display;
        main_menu::unpress(&mut commands, &mut buttons);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.insert_resource(ButtonInput::<KeyCode>::default())
            .insert_resource(main_menu::MainMenu { open: false })
            .insert_resource(browser::Browser::new(false, 0))
            .insert_resource(settings::Settings::default())
            .insert_resource(Range::default())
            .insert_resource(Player::default())
            .init_resource::<EscapeMenu>()
            .init_resource::<match_lobby::MatchLobby>()
            .init_resource::<server_controls::ServerControls>()
            .init_resource::<level_editor::LevelEditor>()
            .init_resource::<kit_menu::KitMenu>()
            .init_resource::<theater::Theater>()
            .init_resource::<watch::Watch>()
            .init_resource::<Controls>()
            .init_resource::<muzzle_flash::MuzzleFlashes>()
            .add_systems(Startup, setup)
            .add_systems(Update, update);
        app.update();
        app
    }

    fn escape(app: &mut App) {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.press(KeyCode::Escape);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(KeyCode::Escape);
        keys.clear();
    }

    fn press(app: &mut App, choice: Choice) {
        let world = app.world_mut();
        let mut buttons = world.query::<(Entity, &Choice)>();
        let pressed: Vec<_> = buttons
            .iter(world)
            .filter(|(_, c)| **c == choice)
            .map(|(e, _)| e)
            .collect();
        for entity in pressed {
            world
                .entity_mut(entity)
                .insert(crate::client::hud_style::Pressed);
        }
        app.update();
    }

    fn shown(app: &mut App) -> bool {
        let world = app.world_mut();
        world
            .query_filtered::<&Node, With<EscapePanel>>()
            .single(world)
            .unwrap()
            .display
            == Display::Flex
    }

    #[test]
    fn escape_opens_and_closes_it_and_resume_closes_it() {
        let mut app = app();
        assert!(!shown(&mut app), "hidden in play");
        escape(&mut app);
        assert!(shown(&mut app), "Escape opens it");
        escape(&mut app);
        assert!(!shown(&mut app), "Escape again closes it");
        escape(&mut app);
        press(&mut app, Choice::Resume);
        assert!(!shown(&mut app), "RESUME closes it");
        assert!(!app.world().resource::<main_menu::MainMenu>().open);
    }

    #[test]
    fn settings_and_the_server_browser_open_from_here_and_return() {
        let mut app = app();
        escape(&mut app);
        press(&mut app, Choice::Settings);
        app.update();
        assert!(app.world().resource::<settings::Settings>().open);
        assert!(!shown(&mut app), "the settings take its place");
        app.world_mut().resource_mut::<settings::Settings>().open = false;
        app.update();
        assert!(shown(&mut app), "back when they close");

        press(&mut app, Choice::ServerBrowser);
        app.update();
        assert!(app.world().resource::<browser::Browser>().open);
        assert!(!shown(&mut app));
        app.world_mut().resource_mut::<browser::Browser>().open = false;
        app.update();
        assert!(shown(&mut app));
        assert!(!app.world().resource::<main_menu::MainMenu>().open);
    }

    #[test]
    fn escape_belongs_to_an_open_panel() {
        let mut app = app();
        app.world_mut().resource_mut::<settings::Settings>().open = true;
        escape(&mut app);
        assert!(
            !shown(&mut app),
            "Escape closes the settings, not opens this"
        );
        app.world_mut().resource_mut::<settings::Settings>().open = false;
        app.update();
        assert!(!shown(&mut app), "nor once the settings are gone");

        app.world_mut().resource_mut::<Controls>().draft = Some("gg".into());
        escape(&mut app);
        assert!(!shown(&mut app), "Escape cancels the chat line");
        app.world_mut().resource_mut::<Controls>().draft = None;

        app.world_mut().resource_mut::<main_menu::MainMenu>().open = true;
        escape(&mut app);
        assert!(!shown(&mut app), "the main menu has no Escape menu over it");
    }

    #[test]
    fn main_menu_leaves_the_match_for_the_menu_over_the_offline_range() {
        let mut app = app();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = net::serve(listener, Level::Embassy, &[], net::GameMode::Deathmatch);
        });
        let session = net::Client::with_latency(&addr, 0).expect("joins a local Embassy server");
        let (embassy, player) = session.world();
        assert_eq!(embassy.3, Level::Embassy);
        escape(&mut app);
        assert!(shown(&mut app));
        app.insert_resource(session)
            .insert_resource(embassy)
            .insert_resource(player);
        app.update();
        assert!(!shown(&mut app), "joining a server starts in play");
        app.world_mut()
            .resource_mut::<match_lobby::MatchLobby>()
            .open = true;
        escape(&mut app);
        press(&mut app, Choice::MainMenu);
        let world = app.world();
        assert!(
            world.get_resource::<net::Client>().is_none(),
            "left the server"
        );
        assert!(
            world.resource::<main_menu::MainMenu>().open,
            "the menu is up"
        );
        assert_eq!(world.resource::<Range>().3, Level::Range, "over the range");
        assert!(!world.resource::<match_lobby::MatchLobby>().open);
        assert!(!shown(&mut app), "this menu is gone");
    }
}
