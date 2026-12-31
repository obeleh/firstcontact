//! F12 saves a picture of the screen as it is, HUD and menus included.
//! Pictures are BMP files in `screenshots/` beside the game, named like the
//! recordings in `replays/`.

use super::*;
use crate::replay;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    thread::JoinHandle,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const FOLDER: &str = "screenshots";
const NOTICE_TIME: Duration = Duration::from_secs(3);

#[derive(Resource, Default)]
pub(super) struct Screenshots {
    writing: Vec<JoinHandle<io::Result<PathBuf>>>,
    /// When the notice goes away.
    until: Option<Instant>,
}

/// Names each saved file for a moment. It is hidden on the next F12, so it
/// stays out of the pictures.
#[derive(Component)]
pub(super) struct Notice;

pub(super) fn install(app: &mut App) {
    app.init_resource::<Screenshots>()
        .add_systems(Startup, setup)
        .add_systems(
            PreUpdate,
            take.after(bevy::input::InputSystems)
                // F7 takes the keyboard for itself.
                .before(level_editor::design::capture_keyboard),
        )
        .add_systems(Update, report);
}

fn setup(mut commands: Commands) {
    commands
        .spawn((
            Notice,
            Visibility::Hidden,
            GlobalZIndex(600),
            Node {
                position_type: PositionType::Absolute,
                bottom: px(56),
                left: px(0),
                right: px(0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            bevy::ui::FocusPolicy::Pass,
        ))
        .with_child((
            Text::default(),
            TextFont::from_font_size(15.),
            TextColor(scene::color(hud_style::TEXT_PRIMARY)),
            Node {
                padding: UiRect::axes(px(12), px(6)),
                ..default()
            },
            BackgroundColor(hud_style::PANEL_BG_SUBTLE),
            hud_style::panel_outline(hud_style::BORDER_NORMAL),
            bevy::ui::FocusPolicy::Pass,
        ));
}

fn take(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    map: Res<Range>,
    link: Option<Res<net::Client>>,
    mut state: ResMut<Screenshots>,
    mut notice: Single<&mut Visibility, With<Notice>>,
) {
    if !keys.just_pressed(KeyCode::F12) {
        return;
    }
    state.until = None;
    notice.set_if_neq(Visibility::Hidden);
    let mode = link
        .and_then(|l| l.game())
        .map_or_else(|| "Offline".into(), |g| format!("{:?}", g.mode));
    let map = map.title();
    commands.spawn(Screenshot::primary_window()).observe(
        move |event: On<ScreenshotCaptured>, mut state: ResMut<Screenshots>| {
            state.write(event.image.clone(), &mode, &map);
        },
    );
}

impl Screenshots {
    /// The drawing tool passes the marked pixels directly, without its toolbar.
    pub(super) fn write(&mut self, image: Image, mode: &str, map: &str) {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let stem = replay::file_stem(seconds, crate::version(), mode, map);
        self.writing.push(std::thread::spawn(move || {
            let picture = image.try_into_dynamic().map_err(io::Error::other)?;
            let root = settings::game_root()
                .ok_or_else(|| io::Error::other("the game folder was not found"))?;
            save(&root.join(FOLDER), &stem, &picture.to_rgb8())
        }));
    }
}

/// Writes the picture as a new BMP file; an existing one is never replaced.
fn save(dir: &Path, stem: &str, picture: &image::RgbImage) -> io::Result<PathBuf> {
    let mut bytes = io::Cursor::new(Vec::new());
    picture
        .write_to(&mut bytes, image::ImageFormat::Bmp)
        .map_err(io::Error::other)?;
    let (mut file, path) = replay::create_numbered(dir, stem, "bmp")?;
    if let Err(e) = file.write_all(bytes.get_ref()) {
        drop(file);
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    Ok(path)
}

/// Says where a finished picture went, or why it was not saved.
fn report(
    mut state: ResMut<Screenshots>,
    mut notice: Single<(&mut Visibility, &Children), With<Notice>>,
    mut texts: Query<&mut Text>,
) {
    if let Some(done) = state.writing.iter().position(JoinHandle::is_finished) {
        let result = state
            .writing
            .remove(done)
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("saving stopped unexpectedly")));
        let line = match result {
            Ok(path) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                format!("Saved {FOLDER}/{name}")
            }
            Err(e) => format!("The screenshot could not be saved: {e}"),
        };
        if let Some(mut text) = notice.1.first().and_then(|e| texts.get_mut(*e).ok()) {
            text.0 = line;
        }
        state.until = Some(Instant::now() + NOTICE_TIME);
        notice.0.set_if_neq(Visibility::Inherited);
    } else if state.until.is_some_and(|until| Instant::now() >= until) {
        state.until = None;
        notice.0.set_if_neq(Visibility::Hidden);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f12_takes_one_picture_a_press_without_the_notice() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<level_editor::LevelEditor>()
            .init_resource::<level_editor::design::CapturedKeys>()
            .insert_resource(Range::default())
            .add_systems(PreUpdate, level_editor::design::capture_keyboard);
        install(&mut app);
        let shots = |app: &mut App| {
            let world = app.world_mut();
            world.query::<&Screenshot>().iter(world).count()
        };
        app.update();
        assert_eq!(shots(&mut app), 0);

        // An earlier notice is up, and F7 owns the keyboard.
        let world = app.world_mut();
        let mut notices = world.query_filtered::<&mut Visibility, With<Notice>>();
        *notices.single_mut(world).unwrap() = Visibility::Inherited;
        world.resource_mut::<level_editor::LevelEditor>().designing = true;
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F12);
        app.update();
        assert_eq!(shots(&mut app), 1);
        let world = app.world_mut();
        assert_eq!(*notices.single(world).unwrap(), Visibility::Hidden);

        world.resource_mut::<ButtonInput<KeyCode>>().clear();
        app.update();
        assert_eq!(shots(&mut app), 1, "holding F12 takes no more");
    }

    #[test]
    fn pictures_are_bmp_files_named_like_recordings() {
        let dir =
            std::env::temp_dir().join(format!("fc-screenshots-{:016x}", getrandom::u64().unwrap()));
        let picture =
            image::RgbImage::from_fn(5, 3, |x, y| image::Rgb([x as u8 * 40, y as u8 * 70, 200]));
        let stem = replay::file_stem(1_798_588_800, "0.1.0", "Offline", "Embassy");
        let first = save(&dir, &stem, &picture).unwrap();
        let second = save(&dir, &stem, &picture).unwrap();
        let name = |p: &Path| p.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(name(&first), "20261230_00-00-00_0.1.0_Offline_Embassy.bmp");
        assert_eq!(
            name(&second),
            "20261230_00-00-00_0.1.0_Offline_Embassy-2.bmp"
        );
        let bytes = std::fs::read(&first).unwrap();
        assert!(bytes.starts_with(b"BM"));
        assert_eq!(image::load_from_memory(&bytes).unwrap().to_rgb8(), picture);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
