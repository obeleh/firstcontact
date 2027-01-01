//! Loading screen (#183). It covers the world while the game builds a map,
//! at startup and after a join, until the world is finished, and it holds the
//! spawn until then.
//!
//! From the first frame the window clears to the screen's dark background,
//! and the art fades in once the renderer can draw it, so the player never
//! sees a grey or white window.
//! Building a large map then occupies the main thread, and with it the
//! network and the renderer, for many seconds. The screen stays up after the
//! build while shaders compile, the light bakes and textures stream in, and
//! until frames arrive on time again and the CPU has stayed below
//! [`CPU_LIMIT`] for [`CALM`]. The server keeps a loading player out of the
//! world and tolerates the silence.
//!
//! The backdrop is `assets/loading/<map>.jpg|png` when there is one, else
//! `assets/loading/startup.png`. The map's minimap chart sits in front of it.

use super::{indirect, minimap, scene, texture_stream};
use crate::net;
use crate::sim::Range;
use bevy::prelude::*;
use bevy::render::render_resource::{
    CachedPipelineState, Extent3d, PipelineCache, TextureDimension, TextureFormat,
};
use bevy::render::{Render, RenderApp, RenderSystems};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use sysinfo::{CpuRefreshKind, RefreshKind, System};

/// The spawn waits for total CPU use to stay below this, in percent.
const CPU_LIMIT: f32 = 90.;
/// How long the CPU and frame times must stay calm before the spawn.
const CALM: Duration = Duration::from_secs(1);
/// A frame longer than this means the main thread or the GPU is still busy.
const SLOW_FRAME: Duration = Duration::from_millis(100);
/// Spawn anyway once the built scene has waited this long for calm, so a
/// machine kept busy by other programs can still play. It stays well inside
/// the server's loading deadline.
const MAX_SETTLE: Duration = Duration::from_secs(45);
/// Frames the screen is shown before a map build may block the main thread.
/// Rendering is pipelined, so the first shown frame reaches the window a
/// frame or two later.
const SHOWN_BEFORE_BUILD: u32 = 3;
/// The renderer compiles the screen's shaders in the background and draws
/// nothing until they are ready. The screen counts as drawn once no shader
/// is waiting, at least this long after it appeared...
const DRAW_AT_LEAST: Duration = Duration::from_millis(250);
/// ...or after this long in any case.
const DRAW_AT_MOST: Duration = Duration::from_secs(3);
/// The art fades in over this long once it can be drawn.
const FADE: Duration = Duration::from_millis(300);
/// When the world is finished the art fades to the background over this
/// long, and the world then fades in over [`FADE`].
const FADE_OUT: Duration = Duration::from_millis(250);
/// No map build before this long after the screen appeared: the window's
/// fullscreen animation at startup would freeze halfway.
const BUILD_AFTER: Duration = Duration::from_millis(900);
/// The longest side of the chart drawn as art.
const CHART_RES: u32 = 768;
/// Behind the art, and the window's clear colour while the screen is up: a
/// resize or the fullscreen switch shows the clear colour for a frame
/// before the screen is laid out again.
const BACKGROUND: Color = Color::srgb_u8(0x11, 0x16, 0x15);
/// Backdrop for maps without their own painting.
const STARTUP_ART: &str = "startup.png";

#[derive(Component)]
pub(super) struct Root;
#[derive(Component)]
pub(super) struct Backdrop;
#[derive(Component)]
pub(super) struct Chart;
#[derive(Component)]
pub(super) struct Title;
#[derive(Component)]
pub(super) struct Status;
#[derive(Component)]
pub(super) struct Bar;
/// Above the screen: covers it until it can be drawn, and fades through the
/// background from the finished screen to the world.
#[derive(Component)]
pub(super) struct Veil;

/// Whether the machine has settled enough to spawn.
#[derive(Default)]
struct Settle {
    /// Since when every CPU sample and frame has been calm.
    calm_since: Option<Instant>,
    /// When the scene was found built.
    built_at: Option<Instant>,
    cpu: Option<f32>,
}
impl Settle {
    /// Records a CPU sample or a frame time. True once the calm has lasted.
    fn observe(&mut self, now: Instant, busy: bool) -> bool {
        if busy {
            self.calm_since = None;
        }
        now.duration_since(*self.calm_since.get_or_insert(now)) >= CALM
    }
}

/// A map and its revision.
type Key = (crate::sim::Level, Option<[u8; 32]>);

/// The renderer's progress, counted in the render world.
#[derive(Resource)]
struct Progress(Arc<Compiling>);

#[derive(Default)]
struct Compiling {
    /// Pipelines still compiling.
    waiting: AtomicUsize,
    /// Pipelines ready to draw.
    ready: AtomicUsize,
    /// Frames rendered.
    frames: AtomicUsize,
}

impl Compiling {
    fn waiting(&self) -> usize {
        self.waiting.load(Ordering::Relaxed)
    }
    /// Whether the renderer has drawn with every pipeline it asked for. The
    /// counts start at zero before the first rendered frame asks for any.
    fn drawing(&self) -> bool {
        self.frames.load(Ordering::Relaxed) >= SHOWN_BEFORE_BUILD as usize
            && self.ready.load(Ordering::Relaxed) > 0
            && self.waiting() == 0
    }
}

#[derive(Resource)]
pub(super) struct Loading {
    system: Option<System>,
    sampled: Option<Instant>,
    settle: Settle,
    /// The map the art shows.
    drawn: Option<Key>,
    /// The map whose world is finished.
    ready: Option<Key>,
    chart: Handle<Image>,
    /// Frames shown since the screen last appeared.
    frames: u32,
    /// When the screen last appeared.
    since: Option<Instant>,
    /// The frame and time by which the screen could be drawn.
    shown: Option<(u32, Instant)>,
    /// The world's clear colour, put back when the screen hides.
    clear: Option<Color>,
    /// Since when the finished screen fades out.
    leaving: Option<Instant>,
    /// Since when the world fades in after the screen.
    unveiling: Option<Instant>,
}

/// The mode a window opened hidden and windowed takes once it is painted.
#[cfg(target_os = "macos")]
#[derive(Resource)]
struct Reveal(bevy::window::WindowMode);

/// Adds the screen. With `reveal` the window opens hidden and windowed: a
/// macOS window paints itself white until its background is set, and going
/// fullscreen shows it at once. Only macOS opens it hidden.
pub(super) fn install(app: &mut App, reveal: Option<bevy::window::WindowMode>) {
    #[cfg(target_os = "macos")]
    if let Some(mode) = reveal {
        app.insert_resource(Reveal(mode));
    }
    #[cfg(not(target_os = "macos"))]
    debug_assert!(reveal.is_none());
    let compiling = Arc::new(Compiling::default());
    let count = compiling.clone();
    app.insert_resource(Progress(compiling))
        .add_systems(
            Startup,
            move |commands: Commands, images: ResMut<Assets<Image>>, assets: Res<AssetServer>| {
                setup(commands, images, assets)
            },
        )
        .add_systems(Update, update.after(scene::scenery));
    #[cfg(target_os = "macos")]
    app.add_systems(PreStartup, dark_window)
        .add_systems(First, dark_window);
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(
            Render,
            (move |cache: Res<PipelineCache>| {
                count
                    .waiting
                    .store(cache.waiting_pipelines().count(), Ordering::Relaxed);
                let ready = cache
                    .pipelines()
                    .filter(|p| matches!(p.state, CachedPipelineState::Ok(_)))
                    .count();
                count.ready.store(ready, Ordering::Relaxed);
                count.frames.fetch_add(1, Ordering::Relaxed);
            })
            .in_set(RenderSystems::Cleanup),
        );
    }
}

/// Paints the new window's own background, which macOS shows until the first
/// frame arrives, then shows a window that was opened hidden.
#[cfg(target_os = "macos")]
#[allow(clippy::type_complexity)]
fn dark_window(
    mut commands: Commands,
    mut windows: Query<
        (&bevy::window::RawHandleWrapper, &mut Window),
        (
            With<bevy::window::PrimaryWindow>,
            Added<bevy::window::RawHandleWrapper>,
        ),
    >,
    reveal: Option<Res<Reveal>>,
    // AppKit is only safe to call from the main thread.
    _main: bevy::ecs::system::NonSendMarker,
) {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    for (handle, mut shown) in &mut windows {
        if let Some(reveal) = &reveal {
            shown.visible = true;
            shown.focused = true;
            shown.mode = reveal.0;
            // It opened without a title bar, so it grows into fullscreen as
            // one dark surface. Going windowed later puts the bar back.
            shown.decorations = reveal.0 == bevy::window::WindowMode::Windowed;
            commands.remove_resource::<Reveal>();
        }
        let raw_window_handle::RawWindowHandle::AppKit(view) = handle.get_window_handle() else {
            continue;
        };
        let [r, g, b, _] = BACKGROUND.to_srgba().to_f32_array();
        // SAFETY: on the main thread, `ns_view` is the window's live NSView,
        // and these are documented AppKit messages with matching types.
        unsafe {
            let view = view.ns_view.as_ptr().cast::<AnyObject>();
            let window: *mut AnyObject = msg_send![view, window];
            if window.is_null() {
                continue;
            }
            let colour: *mut AnyObject = msg_send![
                class!(NSColor),
                colorWithSRGBRed: r as f64,
                green: g as f64,
                blue: b as f64,
                alpha: 1.0f64
            ];
            let _: () = msg_send![window, setBackgroundColor: colour];
            debug!("painted the window background");
        }
    }
}

/// A file under `assets/loading`, if the game ships one.
fn loading_file(assets: &AssetServer, file: &str) -> Option<Handle<Image>> {
    Path::new("assets/loading")
        .join(file)
        .is_file()
        .then(|| assets.load(format!("loading/{file}")))
}

fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>, assets: Res<AssetServer>) {
    let chart = images.add(Image::default());
    commands.insert_resource(Loading {
        system: None,
        sampled: None,
        settle: default(),
        drawn: None,
        ready: None,
        chart: chart.clone(),
        frames: 0,
        since: None,
        shown: None,
        clear: None,
        leaving: None,
        unveiling: None,
    });
    let backdrop = loading_file(&assets, STARTUP_ART);
    // Shown from the first frame: the first map is built right after it.
    commands
        .spawn((
            Root,
            GlobalZIndex(50),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
            BackgroundColor(BACKGROUND),
        ))
        .with_children(|root| {
            root.spawn((
                Backdrop,
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100),
                    height: percent(100),
                    // Without art the plain background shows.
                    display: if backdrop.is_some() {
                        Display::Flex
                    } else {
                        Display::None
                    },
                    ..default()
                },
                ImageNode::new(backdrop.unwrap_or_default()),
            ));
            // Darken the lower half so the text reads over any painting.
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
                BackgroundGradient::from(LinearGradient::to_bottom(vec![
                    ColorStop::new(Color::NONE, percent(35)),
                    ColorStop::new(Color::srgba(0.01, 0.02, 0.015, 0.88), percent(100)),
                ])),
            ));
            root.spawn(Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::FlexEnd,
                padding: UiRect::all(percent(5)),
                row_gap: px(12),
                ..default()
            })
            .with_children(|column| {
                column.spawn((
                    Chart,
                    ImageNode::new(chart),
                    Node {
                        width: px(240),
                        height: px(240),
                        margin: UiRect::bottom(px(12)),
                        display: Display::None,
                        ..default()
                    },
                    Outline::new(px(1), px(0), super::hud_style::BORDER_NORMAL),
                ));
                column.spawn((
                    Title,
                    Text::new("FIRST CONTACT"),
                    TextFont {
                        font_size: FontSize::Px(44.),
                        ..default()
                    },
                    TextColor(super::hud_style::MENU_TITLE),
                ));
                column
                    .spawn((
                        Node {
                            width: px(520),
                            max_width: percent(90),
                            height: px(4),
                            ..default()
                        },
                        BackgroundColor(super::hud_style::MENU_BUTTON),
                    ))
                    .with_child((
                        Bar,
                        Node {
                            width: percent(10),
                            height: percent(100),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.49, 0.77, 0.63)),
                    ));
                column.spawn((
                    Status,
                    Text::new("Starting"),
                    TextFont {
                        font_size: FontSize::Px(18.),
                        ..default()
                    },
                    TextColor(super::hud_style::MENU_TEXT),
                ));
            });
        });
    commands.spawn((
        Veil,
        GlobalZIndex(51),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        BackgroundColor(BACKGROUND),
        // The world's menu stays clickable while it fades in.
        bevy::picking::Pickable::IGNORE,
    ));
}

/// Whether the screen must stay up: a joined map is loading, a reconnection
/// or switch is under way, or, away from a server, the map's world is not
/// finished yet.
fn needed(link: Option<&net::Client>, ready: bool) -> bool {
    match link {
        Some(l) if l.error.is_none() => l.loading() || l.join_progress().is_some(),
        _ => !ready,
    }
}

/// Run condition for the map build: wait until the screen has been drawn,
/// so the build's long frame freezes on the screen and not on a grey window.
pub(super) fn may_build(
    state: Option<Res<Loading>>,
    link: Option<Res<net::Client>>,
    map: Res<Range>,
) -> bool {
    let Some(state) = state else {
        return true;
    };
    !needed(link.as_deref(), state.ready == Some((map.3, map.4)))
        || state.since.is_some_and(|at| at.elapsed() >= BUILD_AFTER)
            && state.shown.is_some_and(|(frame, at)| {
                at.elapsed() >= FADE && state.frames >= frame + SHOWN_BEFORE_BUILD
            })
}

/// The map's name as a file stem.
fn stem(map: &Range) -> String {
    map.5
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

/// Draws `map`'s minimap chart into `chart`. False when it has none.
fn draw_chart(map: &Range, images: &mut Assets<Image>, chart: &Handle<Image>) -> bool {
    let Some((size, pixels, _, _)) = minimap::draw(map, |_| CHART_RES) else {
        return false;
    };
    let image = Image::new(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    );
    images.insert(chart, image).is_ok()
}

/// What the finished scene still waits for, if anything.
fn unfinished(compiling: usize, relighting: bool, streaming: bool) -> Option<&'static str> {
    if compiling > 0 {
        Some("Compiling shaders")
    } else if relighting {
        Some("Baking the light")
    } else if streaming {
        Some("Loading textures")
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update(
    link: Option<ResMut<net::Client>>,
    map: Res<Range>,
    time: Res<Time<Real>>,
    scenery: Query<&scene::Scenery>,
    mut state: ResMut<Loading>,
    compiling: Res<Progress>,
    (relighting, textures, mut clear): (
        Option<Res<indirect::Relighting>>,
        Option<Res<texture_stream::Stream>>,
        ResMut<ClearColor>,
    ),
    assets: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut veil: Single<(&mut BackgroundColor, &mut Node), With<Veil>>,
    mut root: Single<&mut Node, (With<Root>, Without<Bar>, Without<Chart>, Without<Veil>)>,
    mut bar: Single<&mut Node, (With<Bar>, Without<Root>, Without<Chart>, Without<Veil>)>,
    mut chart: Single<&mut Node, (With<Chart>, Without<Root>, Without<Bar>, Without<Veil>)>,
    mut backdrop: Single<
        (&mut ImageNode, &mut Node),
        (
            With<Backdrop>,
            Without<Root>,
            Without<Bar>,
            Without<Chart>,
            Without<Veil>,
        ),
    >,
    mut title: Single<&mut Text, (With<Title>, Without<Status>)>,
    mut status: Single<&mut Text, (With<Status>, Without<Title>)>,
) {
    let key = (map.3, map.4);
    let built = scenery.iter().any(|s| (s.0, s.1) == key);
    let now = Instant::now();
    let (veil_colour, veil_node) = &mut *veil;
    if let Some(at) = state.leaving {
        let out = now.duration_since(at).as_secs_f32() / FADE_OUT.as_secs_f32();
        if out < 1. {
            veil_colour.0 = BACKGROUND.with_alpha(out);
            return;
        }
        state.leaving = None;
        state.ready = Some(key);
        state.unveiling = Some(now);
    }
    if !needed(link.as_deref(), state.ready == Some(key)) {
        // The map in use needs no screen if the link drops back to it.
        state.ready = Some(key);
        if let Some(world) = state.clear.take() {
            clear.0 = world;
        }
        if root.display != Display::None {
            root.display = Display::None;
            state.frames = 0;
            state.since = None;
            state.shown = None;
            state.settle = default();
        }
        let shown = state.unveiling.map_or(1., |at| {
            now.duration_since(at).as_secs_f32() / FADE.as_secs_f32()
        });
        veil_colour.0 = BACKGROUND.with_alpha(1. - shown.min(1.));
        if shown >= 1. {
            state.unveiling = None;
            veil_node.display = Display::None;
        }
        return;
    }
    state.unveiling = None;
    if root.display == Display::None {
        root.display = Display::Flex;
    }
    veil_node.display = Display::Flex;
    if state.clear.is_none() {
        state.clear = Some(std::mem::replace(&mut clear.0, BACKGROUND));
    }
    state.frames = state.frames.saturating_add(1);
    let since = *state.since.get_or_insert(now);
    let pipelines = compiling.0.waiting();
    if state.drawn != Some(key) {
        state.drawn = Some(key);
        let painted = ["jpg", "png"]
            .into_iter()
            .find_map(|ext| loading_file(&assets, &format!("{}.{ext}", stem(&map))))
            .or_else(|| loading_file(&assets, STARTUP_ART));
        let (image, node) = &mut *backdrop;
        node.display = if painted.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if let Some(painted) = painted {
            image.image = painted;
        }
        let shown = link.is_some() && draw_chart(&map, &mut images, &state.chart);
        chart.display = if shown { Display::Flex } else { Display::None };
    }
    if state.shown.is_none() {
        let art = backdrop.1.display == Display::None || images.contains(&backdrop.0.image);
        let waited = now.duration_since(since);
        if state.frames >= SHOWN_BEFORE_BUILD
            && (art && compiling.0.drawing() && waited >= DRAW_AT_LEAST || waited >= DRAW_AT_MOST)
        {
            info!("loading screen drawn after {} ms", waited.as_millis());
            state.shown = Some((state.frames, now));
        }
    }
    let faded = state.shown.map_or(0., |(_, at)| {
        now.duration_since(at).as_secs_f32() / FADE.as_secs_f32()
    });
    veil_colour.0 = BACKGROUND.with_alpha(1. - faded.min(1.));
    // While a reconnection or switch downloads, the old map is still loaded.
    if let Some(link) = link.as_deref()
        && link.error.is_none()
        && let Some(progress) = link.join_progress()
    {
        title.0 = match link.map_switching() {
            Some(slug) => format!("Switching to {slug}"),
            None => "Reconnecting".into(),
        };
        status.0 = progress.label();
        bar.width = percent(progress.percent as f32 * 0.4);
        return;
    }
    let mut link = link.filter(|l| l.error.is_none());
    title.0 = match link {
        Some(_) => map.title().to_uppercase(),
        None => "FIRST CONTACT".into(),
    };
    if !built || link.as_ref().is_some_and(|l| map.4 != Some(l.revision())) {
        status.0 = match link {
            Some(_) => "Building the map".into(),
            None => format!("Building {}", map.title()),
        };
        bar.width = percent(40);
        return;
    }
    let built_at = *state.settle.built_at.get_or_insert(now);
    let waiting = unfinished(
        pipelines,
        relighting.is_some_and(|r| r.0),
        textures.is_some_and(|t| t.busy()),
    );
    // Unfinished work or a slow frame resets the calm as a busy CPU does.
    let slow = time.delta() > SLOW_FRAME;
    let mut calm = state.settle.observe(now, slow || waiting.is_some());
    if state
        .sampled
        .is_none_or(|at| now.duration_since(at) >= sysinfo::MINIMUM_CPU_UPDATE_INTERVAL)
    {
        state.sampled = Some(now);
        let system = state.system.get_or_insert_with(|| {
            System::new_with_specifics(
                RefreshKind::nothing().with_cpu(CpuRefreshKind::nothing().with_cpu_usage()),
            )
        });
        system.refresh_cpu_usage();
        let cpu = system.global_cpu_usage();
        // The first reading has no earlier one to compare with.
        if state.settle.cpu.is_some() {
            calm = state.settle.observe(now, cpu >= CPU_LIMIT) && calm;
        }
        state.settle.cpu = Some(cpu);
    }
    let waited = now.duration_since(built_at);
    let progress = waited.as_secs_f32() / MAX_SETTLE.as_secs_f32();
    bar.width = percent(50. + 50. * progress.min(1.));
    status.0 = match (waiting, state.settle.cpu) {
        (Some(what), _) => what.into(),
        (None, Some(cpu)) if cpu >= CPU_LIMIT => {
            format!("Waiting for the computer to settle (CPU {cpu:.0}%)")
        }
        _ => "Getting ready".into(),
    };
    if calm || waited >= MAX_SETTLE {
        info!(
            "{} ready {:.1} s after it was built",
            map.title(),
            waited.as_secs_f32()
        );
        state.leaving = Some(now);
        if let Some(link) = link.as_deref_mut()
            && let Err(e) = link.spawn()
        {
            link.error = Some(e.to_string());
        }
        // The sampler is only needed while loading.
        state.system = None;
        state.sampled = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spawn_waits_for_a_full_second_of_calm() {
        let start = Instant::now();
        let mut settle = Settle::default();
        assert!(!settle.observe(start, false));
        assert!(!settle.observe(start + Duration::from_millis(900), false));
        // A busy sample starts the second again.
        assert!(!settle.observe(start + Duration::from_millis(950), true));
        assert!(!settle.observe(start + Duration::from_millis(1500), false));
        assert!(settle.observe(start + Duration::from_millis(1950), false));
    }

    #[test]
    fn the_screen_stays_up_until_the_world_is_finished() {
        assert!(needed(None, false));
        assert!(!needed(None, true));
        assert_eq!(unfinished(2, true, true), Some("Compiling shaders"));
        assert_eq!(unfinished(0, true, false), Some("Baking the light"));
        assert_eq!(unfinished(0, false, true), Some("Loading textures"));
        assert_eq!(unfinished(0, false, false), None);
    }
}
