//! Borderless fullscreen (#286). The game opens borderless on the monitor it
//! starts on; F11 or Alt+Enter switches between that and a window, and the
//! choice is saved in the settings file for the next start.
use super::settings::Settings;
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};

/// The window mode for the saved choice.
pub fn mode(fullscreen: bool) -> WindowMode {
    if fullscreen {
        WindowMode::BorderlessFullscreen(MonitorSelection::Current)
    } else {
        WindowMode::Windowed
    }
}

/// Alt is held: Enter then toggles fullscreen and does not open chat.
pub fn alt_held(keys: &ButtonInput<KeyCode>) -> bool {
    keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight])
}

/// The key press that toggles fullscreen this frame.
pub fn toggle_pressed(keys: &ButtonInput<KeyCode>) -> bool {
    keys.just_pressed(KeyCode::F11)
        || (alt_held(keys) && keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]))
}

/// Switch between borderless fullscreen and a window, and save the choice.
pub fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    mut prefs: ResMut<Settings>,
    mut window: Query<&mut Window, With<PrimaryWindow>>,
) {
    if !toggle_pressed(&keys) {
        return;
    }
    let Ok(mut window) = window.single_mut() else {
        return;
    };
    let on = matches!(window.mode, WindowMode::Windowed);
    window.mode = mode(on);
    // A window that started fullscreen opened without a title bar.
    if !on {
        window.decorations = true;
    }
    prefs.set_fullscreen(on);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(fullscreen: bool) -> App {
        let mut app = App::new();
        let mut prefs = Settings::fresh();
        prefs.set_fullscreen(fullscreen);
        app.insert_resource(prefs)
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, toggle);
        app.world_mut().spawn((
            Window {
                mode: mode(fullscreen),
                ..default()
            },
            PrimaryWindow,
        ));
        app
    }

    fn press(app: &mut App, keys: &[KeyCode]) {
        let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        input.reset_all();
        for k in keys {
            input.press(*k);
        }
        app.update();
        let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        input.release_all();
        input.clear();
    }

    fn window_mode(app: &mut App) -> WindowMode {
        app.world_mut()
            .query_filtered::<&Window, With<PrimaryWindow>>()
            .single(app.world())
            .unwrap()
            .mode
    }

    #[test]
    fn f11_and_alt_enter_switch_between_borderless_and_a_window() {
        let mut app = app(true);
        press(&mut app, &[KeyCode::F11]);
        assert_eq!(window_mode(&mut app), WindowMode::Windowed);
        assert!(!app.world().resource::<Settings>().fullscreen());
        press(&mut app, &[KeyCode::AltLeft, KeyCode::Enter]);
        assert_eq!(
            window_mode(&mut app),
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        );
        assert!(app.world().resource::<Settings>().fullscreen());
        press(&mut app, &[KeyCode::AltRight, KeyCode::NumpadEnter]);
        assert_eq!(window_mode(&mut app), WindowMode::Windowed);
    }

    #[test]
    fn enter_alone_leaves_the_window_as_it_is() {
        let mut app = app(false);
        press(&mut app, &[KeyCode::Enter]);
        press(&mut app, &[KeyCode::AltLeft]);
        assert_eq!(window_mode(&mut app), WindowMode::Windowed);
        assert!(!app.world().resource::<Settings>().fullscreen());
    }
}
