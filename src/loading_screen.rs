//! Loading screen (#183). It covers the world while the client builds the map
//! it joined or switched to, and holds the spawn until the machine settles.
//!
//! Building a large map can occupy the main thread, and with it the network,
//! for many seconds. The server keeps a loading player out of the world and
//! tolerates the silence. The client asks to spawn only once the scene is
//! built, frames arrive on time again and the CPU has stayed below
//! [`CPU_LIMIT`] for [`CALM`].
//!
//! The art is `assets/loading/<map>.jpg` or `.png` when there is one, and
//! otherwise the map's minimap chart.

use super::{minimap, scene};
use crate::net;
use crate::sim::Range;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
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
/// The longest side of the chart drawn as art.
const CHART_RES: u32 = 1024;

#[derive(Component)]
pub(super) struct Root;
#[derive(Component)]
pub(super) struct Art;
#[derive(Component)]
pub(super) struct Title;
#[derive(Component)]
pub(super) struct Status;
#[derive(Component)]
pub(super) struct Bar;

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

#[derive(Resource)]
pub(super) struct Loading {
    system: Option<System>,
    sampled: Option<Instant>,
    settle: Settle,
    /// The map the art shows.
    drawn: Option<(crate::sim::Level, Option<[u8; 32]>)>,
    image: Handle<Image>,
    shown: bool,
}

pub(super) fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let image = images.add(Image::default());
    commands.insert_resource(Loading {
        system: None,
        sampled: None,
        settle: default(),
        drawn: None,
        image: image.clone(),
        shown: false,
    });
    commands
        .spawn((
            Root,
            GlobalZIndex(50),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: px(18),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgb(0.015, 0.025, 0.02)),
        ))
        .with_children(|root| {
            root.spawn((
                Art,
                ImageNode::new(image),
                Node {
                    max_width: percent(80),
                    max_height: percent(70),
                    ..default()
                },
            ));
            root.spawn((
                Title,
                Text::default(),
                TextFont {
                    font_size: FontSize::Px(30.),
                    ..default()
                },
                TextColor(super::hud_style::MENU_TITLE),
            ));
            root.spawn((
                Node {
                    width: px(420),
                    max_width: percent(80),
                    height: px(4),
                    ..default()
                },
                BackgroundColor(super::hud_style::MENU_BUTTON),
            ))
            .with_child((
                Bar,
                Node {
                    width: percent(0),
                    height: percent(100),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.49, 0.77, 0.63)),
            ));
            root.spawn((
                Status,
                Text::default(),
                TextFont {
                    font_size: FontSize::Px(16.),
                    ..default()
                },
                TextColor(super::hud_style::MENU_TEXT),
            ));
        });
}

/// The loading art for `map`: its painting when there is one, else its
/// chart drawn into `chart`.
fn art(
    map: &Range,
    assets: &AssetServer,
    images: &mut Assets<Image>,
    chart: &Handle<Image>,
) -> Handle<Image> {
    let name: String = map
        .5
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let root = std::path::Path::new("assets/loading");
    for ext in ["jpg", "png"] {
        let file = format!("{name}.{ext}");
        if !name.is_empty() && root.join(&file).is_file() {
            return assets.load(format!("loading/{file}"));
        }
    }
    let image = match minimap::draw(map, |_| CHART_RES) {
        Some((size, pixels, _, _)) => Image::new(
            Extent3d {
                width: size.x,
                height: size.y,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            pixels,
            TextureFormat::Rgba8UnormSrgb,
            default(),
        ),
        None => Image::default(),
    };
    let _ = images.insert(chart, image);
    chart.clone()
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update(
    link: Option<ResMut<net::Client>>,
    map: Res<Range>,
    time: Res<Time<Real>>,
    scenery: Query<&scene::Scenery>,
    mut state: ResMut<Loading>,
    assets: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut root: Single<&mut Node, (With<Root>, Without<Bar>)>,
    mut bar: Single<&mut Node, (With<Bar>, Without<Root>)>,
    mut title: Single<&mut Text, (With<Title>, Without<Status>)>,
    mut status: Single<&mut Text, (With<Status>, Without<Title>)>,
    mut shown_art: Single<&mut ImageNode, With<Art>>,
) {
    let Some(mut link) = link else {
        hide(&mut state, &mut root);
        return;
    };
    let now = Instant::now();
    let joining = link.join_progress();
    if link.error.is_some() || !link.loading() && joining.is_none() {
        hide(&mut state, &mut root);
        return;
    }
    if !state.shown {
        state.shown = true;
        state.settle = default();
        root.display = Display::Flex;
    }
    // While a reconnection or switch downloads, the old map is still loaded.
    if let Some(progress) = joining {
        title.0 = match link.map_switching() {
            Some(slug) => format!("Switching to {slug}"),
            None => "Reconnecting".into(),
        };
        status.0 = progress.label();
        bar.width = percent(progress.percent as f32 * 0.5);
        return;
    }
    let key = (map.3, map.4);
    if state.drawn != Some(key) {
        state.drawn = Some(key);
        let chart = state.image.clone();
        shown_art.image = art(&map, &assets, &mut images, &chart);
    }
    title.0 = map.title();
    let built =
        map.4 == Some(link.revision()) && scenery.iter().any(|s| s.0 == map.3 && s.1 == map.4);
    if !built {
        status.0 = "Building the map".into();
        bar.width = percent(50);
        return;
    }
    let built_at = *state.settle.built_at.get_or_insert(now);
    // A slow frame resets the calm as a busy CPU does.
    let slow = time.delta() > SLOW_FRAME;
    let mut calm = state.settle.observe(now, slow);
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
            calm = state.settle.observe(now, cpu >= CPU_LIMIT);
        }
        state.settle.cpu = Some(cpu);
    }
    let waited = now.duration_since(built_at);
    let progress = waited.as_secs_f32() / MAX_SETTLE.as_secs_f32();
    bar.width = percent(50. + 50. * progress.min(1.));
    status.0 = match state.settle.cpu {
        Some(cpu) if cpu >= CPU_LIMIT => {
            format!("Waiting for the computer to settle (CPU {cpu:.0}%)")
        }
        _ => "Getting ready".into(),
    };
    if calm || waited >= MAX_SETTLE {
        if let Err(e) = link.spawn() {
            link.error = Some(e.to_string());
        }
        // The sampler is only needed during a join.
        state.system = None;
        state.sampled = None;
    }
}

fn hide(state: &mut Loading, root: &mut Node) {
    if state.shown {
        state.shown = false;
        root.display = Display::None;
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
}
