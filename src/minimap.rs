//! Bottom-left minimap (#104): the loaded map's ground outline, its
//! structures and trees, with the local player's position and heading.
//! The player shows as an arrowhead with a wide view cone, both turning
//! with their heading (#522).
//! North-up: world -Z points up the panel and +X to the right. The panel
//! is a window [`radius`] metres from its centre to each edge, centred on
//! the player until the chart edge (#225). It spans [`VIEW`] metres, or
//! [`VIEW_SHARE`] of a larger map's longer side (#309). A map closed by
//! invisible perimeter walls charts the square inside them, outlined at
//! the walls, so the view scrolls out to where the map ends (#869).
//!
//! Living teammates show as arrowheads in their team color at their
//! current position, pointing where they face (#522).
//! Enemies show as red blips (#105-#108): an exact dot where you or a
//! teammate last saw them, and a fainter, offset blip where they were
//! heard walking, sprinting or firing nearby. An admin can limit which of
//! these show ([`radar::EnemyMap`]).
//!
//! Objective modes ring their zone under the blips (#268): the smoke
//! capture zone in Capture and the bomb site in Search & Destroy. A dotted
//! circle shows the range of your own and your team's motion sensors (#359).

use super::*;
use crate::sim::chart::{self, Grid, Layer, Shape};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::collections::HashMap;

/// Panel side in logical pixels on a 1080-pixel-high window; the panel
/// keeps this share of the window's shorter side.
const BASE: f32 = 264.;
const SHARE: f32 = BASE / 1080.;
const SIDE: (f32, f32) = (180., 540.);
/// World metres the panel spans on maps up to 375 m across (#309).
const VIEW: f32 = 150.;
/// Share of a larger map's longer side the panel spans instead (#309).
const VIEW_SHARE: f32 = 0.4;

/// World metres from the panel's centre to its edges, for a chart `span`
/// metres along its longer side. The chart's margin is not map. A chart
/// smaller than the view fills the panel instead of floating in it (#504).
fn radius(span: f32) -> f32 {
    let width = span / (1. + 2. * chart::PAD);
    (VIEW_SHARE * width).max(VIEW.min(span)) / 2.
}
/// Longest texture side in texels, matched to the chart's physical pixels.
const RES: (u32, u32) = (128, 2048);

const OUTLINE: [u8; 4] = [124, 196, 160, 255];
const GROUND: [u8; 4] = [44, 60, 52, 255];
const LOW: [u8; 4] = [86, 106, 96, 255];
const TREE: [u8; 4] = [70, 124, 82, 255];
const STRUCTURE: [u8; 4] = [196, 220, 206, 255];
/// The local player's marker: lemon yellow, apart from structures and from
/// gold teammates.
const YOU: u32 = 0xfff200;
/// Arrowhead sides in panel pixels at [`BASE`]: the player's and a
/// teammate's (#522).
const ARROW: f32 = 18.;
const MATE_ARROW: f32 = 14.;
/// The view cone: half its angle, about the game's horizontal field of
/// view, how far it reaches in panel pixels at [`BASE`], and its color.
const CONE_HALF_ANGLE: f32 = std::f32::consts::FRAC_PI_4;
const CONE_REACH: f32 = 46.;
const CONE_COLOR: u32 = 0x9be05a;
/// Texels on a side of the arrowhead and view cone images.
const ARROW_RES: u32 = 32;
const CONE_RES: u32 = 128;

#[cfg(test)]
use net::radar::VAGUE;
use net::radar::{self, BLIPS, Enemy, EnemyMap, SCAN, Track, spotted};

#[derive(Component)]
pub(super) struct Minimap;
/// The clipped square the chart slides under.
#[derive(Component)]
pub(super) struct View;
#[derive(Component)]
pub(super) struct Chart;
#[derive(Component)]
pub(super) struct You;
#[derive(Component)]
pub(super) struct Blip(usize);

/// The marker images, drawn once at startup.
struct Art {
    chart: Handle<Image>,
    arrow: Handle<Image>,
    cone: Handle<Image>,
}

/// Texel `(x, y)` of a `res`-wide image as a point in [-1, 1]², y up.
fn texel_point(x: f32, y: f32, res: u32) -> Vec2 {
    vec2(2. * x / res as f32 - 1., 1. - 2. * y / res as f32)
}

/// Whether `p` lies inside the triangle `a b c`, either winding.
fn in_triangle(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let side = |a: Vec2, b: Vec2| (b - a).perp_dot(p - a);
    let d = [side(a, b), side(b, c), side(c, a)];
    d.iter().all(|&s| s >= 0.) || d.iter().all(|&s| s <= 0.)
}

/// Whether `p`, in [-1, 1]² with y up, lies on an arrowhead pointing up
/// with a notch in its back.
fn on_arrow(p: Vec2) -> bool {
    let (tip, notch) = (vec2(0., 0.92), vec2(0., -0.38));
    let (left, right) = (vec2(-0.74, -0.86), vec2(0.74, -0.86));
    in_triangle(p, tip, left, notch) || in_triangle(p, tip, notch, right)
}

/// Supersampled image from `texel(p)`, the straight-alpha color at a point
/// in [-1, 1]² with y up.
fn render(res: u32, texel: impl Fn(Vec2) -> [f32; 4]) -> Image {
    const N: u32 = 4;
    let mut pixels = Vec::with_capacity((res * res * 4) as usize);
    for y in 0..res {
        for x in 0..res {
            let mut sum = [0.; 4];
            for sy in 0..N {
                for sx in 0..N {
                    let p = texel_point(
                        x as f32 + (sx as f32 + 0.5) / N as f32,
                        y as f32 + (sy as f32 + 0.5) / N as f32,
                        res,
                    );
                    let [r, g, b, a] = texel(p);
                    for (s, v) in sum.iter_mut().zip([r * a, g * a, b * a, a]) {
                        *s += v;
                    }
                }
            }
            let a = sum[3] / (N * N) as f32;
            let rgb = sum.map(|v| if sum[3] > 0. { v / sum[3] } else { 0. });
            pixels.extend(
                [rgb[0], rgb[1], rgb[2], a].map(|v| (v.clamp(0., 1.) * 255.).round() as u8),
            );
        }
    }
    Image::new(
        Extent3d {
            width: res,
            height: res,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    )
}

/// A white arrowhead with a dark rim, pointing up; a tint colors it.
fn arrow_image() -> Image {
    render(ARROW_RES, |p| {
        if on_arrow(p / 0.78) {
            [1., 1., 1., 1.]
        } else if on_arrow(p) {
            [0.05, 0.07, 0.06, 0.9]
        } else {
            [0.; 4]
        }
    })
}

/// The view cone from the image's centre upward: a translucent fan that
/// fades with distance, with brighter edges so its angle reads clearly.
fn cone_image() -> Image {
    let [r, g, b] = rgb(CONE_COLOR);
    render(CONE_RES, move |p| {
        let (reach, off_axis) = (p.length(), p.x.atan2(p.y).abs());
        if reach > 1. || off_axis > CONE_HALF_ANGLE {
            return [0.; 4];
        }
        let fill = 0.5 * (1. - reach).powf(0.6);
        let edge = if CONE_HALF_ANGLE - off_axis < 0.06 {
            0.55 * (1. - reach)
        } else {
            0.
        };
        [r, g, b, (fill + edge).min(0.85)]
    })
}

/// Straight color channels of a hex color, 0 to 1.
fn rgb(hex: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| ((hex >> shift) & 0xff) as f32 / 255.)
}
/// The ring marking a game mode's objective zone (#268).
#[derive(Component)]
pub(super) struct Zone(net::ObjectiveKind);

/// The dotted circle around one of your side's motion sensors (#359).
#[derive(Component)]
pub(super) struct SensorRing(usize);
/// Rings drawn at once: as many as a snapshot sends sensors.
const SENSOR_RINGS: usize = 4;
/// Dots around each sensor ring.
const RING_DOTS: usize = 28;
/// Pale cyan, apart from the team colors, the zones and the enemy blips.
const SENSOR_RING: u32 = 0x8fe3ff;

/// Where dot `i` of a ring sits, as fractions of the ring's bounding
/// square from its top-left corner.
fn ring_dot(i: usize) -> Vec2 {
    let turn = std::f32::consts::TAU * i as f32 / RING_DOTS as f32;
    Vec2::splat(0.5) + 0.5 * Vec2::from_angle(turn)
}

/// Ring color and letter for each kind of objective zone: the pale grey of
/// the capture smoke, and red for the bomb site.
fn zone_style(kind: net::ObjectiveKind) -> (u32, &'static str) {
    match kind {
        net::ObjectiveKind::Capture => (0xd8dde2, "C"),
        net::ObjectiveKind::BombSite => (0xff5a36, "B"),
    }
}

/// World rectangle the texture covers, keyed by the map it was drawn from
/// and the texture resolution, and the panel side it is shown at.
#[derive(Resource, Default)]
pub(super) struct Drawn {
    key: Option<(Level, Option<[u8; 32]>, usize, u32)>,
    min: Vec2,
    span: Vec2,
    side: f32,
}

/// Panel side in logical pixels for a window of `size`.
fn side(size: Vec2) -> f32 {
    (size.min_element() * SHARE).clamp(SIDE.0, SIDE.1)
}

/// Logical pixels per world metre on a panel `side` pixels across, for a
/// chart `span` metres along its longer side.
fn scale(side: f32, span: f32) -> f32 {
    side / (2. * radius(span))
}

/// Texture resolution that gives each physical pixel of a chart spanning
/// `span` metres a texel, on a panel `side` logical pixels across.
fn resolution(side: f32, scale_factor: f32, span: f32) -> u32 {
    ((scale(side, span) * scale_factor * span).round() as u32).clamp(RES.0, RES.1)
}

/// Where a world point sits on the chart of a panel `side` pixels across,
/// in logical pixels from the chart's top-left corner.
fn chart_point(drawn: &Drawn, world: Vec2, side: f32) -> Vec2 {
    (world - drawn.min).clamp(Vec2::ZERO, drawn.span) * scale(side, drawn.span.max_element())
}

/// Follow the player until the chart edge. Centre axes shorter than the view.
fn offset(drawn: &Drawn, feet: Vec2, side: f32) -> Vec2 {
    let span = drawn.span.max_element();
    let half = drawn.span * 0.5;
    let travel = (half - radius(span)).max(Vec2::ZERO);
    let centre = (feet - drawn.min).clamp(half - travel, half + travel);
    Vec2::splat(side / 2.) - centre * scale(side, span)
}

/// The chart for `map`: its baked minimap when it has one (#137), else
/// one drawn from its solids and tall foliage.
fn chart(map: &Range, res: impl Fn(Vec2) -> u32) -> Option<Grid> {
    if let Some(baked) = &map.5.minimap {
        return baked
            .decode()
            .ok()
            .map(|grid| grid.resample(res(grid.span)));
    }
    let barrier = |solid: &Solid| {
        solid
            .collision_only
            .then(|| chart::barrier(&solid.pose, solid.size))
            .flatten()
    };
    let fence = chart::fence(map.0.iter().filter_map(barrier));
    let mut shapes: Vec<Shape> = map
        .0
        .iter()
        // The fence is invisible in the world; the chart's edge shows it.
        .filter(|solid| fence.is_none() || barrier(solid).is_none())
        .map(|solid| Shape::solid(solid.name, &solid.pose, solid.size))
        .collect();
    shapes.extend(
        map.1
            .iter()
            .filter_map(|(name, pose)| Shape::tree(name, pose)),
    );
    // A fenced map is ground up to its fence, outlined where it ends, even
    // where only terrain lies (#869). Otherwise the ground solids bound it.
    let (min, max) = match fence {
        Some((min, max)) => {
            let corners = vec![min, vec2(max.x, min.y), max, vec2(min.x, max.y)];
            shapes.insert(
                0,
                Shape {
                    layer: Layer::Ground,
                    polygon: chart::hull(corners),
                },
            );
            (min, max)
        }
        None => chart::bounds(&shapes)?,
    };
    let (min, span) = chart::padded(min, max);
    let mut grid = Grid::new(min, span, res(span));
    grid.draw_shapes(&shapes);
    Some(grid)
}

/// Rasterise the map into RGBA texels. Returns the texture size and the
/// world rectangle it covers.
fn draw(map: &Range, res: impl Fn(Vec2) -> u32) -> Option<(UVec2, Vec<u8>, Vec2, Vec2)> {
    let grid = chart(map, res)?;
    let size = grid.size;
    let mut pixels = vec![0; grid.cells.len() * 4];
    for (i, texel) in pixels.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as u32 % size.x) as i64, (i as u32 / size.x) as i64);
        let Some(kind) = grid.cells[i] else { continue };
        let edge = [(-1, 0), (1, 0), (0, -1), (0, 1)]
            .iter()
            .any(|(dx, dy)| grid.get(x + dx, y + dy).is_none());
        texel.copy_from_slice(&match kind {
            _ if edge => OUTLINE,
            Layer::Ground => GROUND,
            Layer::Low => LOW,
            Layer::Tree => TREE,
            Layer::Structure => STRUCTURE,
        });
    }
    Some((size, pixels, grid.min, grid.span))
}

pub(super) fn spawn(column: &mut ChildSpawnerCommands, images: &mut Assets<Image>) {
    let art = Art {
        chart: images.add(Image::default()),
        arrow: images.add(arrow_image()),
        cone: images.add(cone_image()),
    };
    column
        .spawn((
            Minimap,
            Node {
                padding: UiRect::all(px(4)),
                ..default()
            },
            BackgroundColor(hud_style::PANEL_BG_SUBTLE),
            hud_style::panel_outline(hud_style::BORDER_NORMAL),
            Visibility::Hidden,
            bevy::ui::FocusPolicy::Pass,
        ))
        .with_children(|panel| {
            panel
                .spawn((
                    View,
                    Node {
                        width: px(BASE),
                        height: px(BASE),
                        overflow: Overflow::clip(),
                        ..default()
                    },
                ))
                .with_children(|view| {
                    spawn_chart(view, art);
                });
        });
}

/// The chart image with the blips and the player's marker on it.
fn spawn_chart(view: &mut ChildSpawnerCommands, art: Art) {
    view.spawn((
        Chart,
        ImageNode::new(art.chart),
        Node {
            position_type: PositionType::Absolute,
            width: px(BASE),
            height: px(BASE),
            ..default()
        },
    ))
    .with_children(|chart| {
        // Zones first, so blips and the player's marker draw over them.
        for kind in [net::ObjectiveKind::Capture, net::ObjectiveKind::BombSite] {
            let (hex, letter) = zone_style(kind);
            let color = scene::color(hex);
            chart
                .spawn((
                    Zone(kind),
                    Node {
                        position_type: PositionType::Absolute,
                        border: UiRect::all(px(2)),
                        border_radius: BorderRadius::MAX,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(color.with_alpha(0.16)),
                    BorderColor::all(color.with_alpha(0.9)),
                    Visibility::Hidden,
                ))
                .with_children(|ring| {
                    ring.spawn((
                        Text::new(letter),
                        TextFont {
                            font_size: FontSize::Px(11.),
                            ..default()
                        },
                        TextColor(color),
                    ));
                });
        }
        let ring_color = scene::color(SENSOR_RING).with_alpha(0.8);
        for slot in 0..SENSOR_RINGS {
            chart
                .spawn((
                    SensorRing(slot),
                    Node {
                        position_type: PositionType::Absolute,
                        ..default()
                    },
                    Visibility::Hidden,
                ))
                .with_children(|ring| {
                    for i in 0..RING_DOTS {
                        let at = ring_dot(i);
                        ring.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: percent(at.x * 100.),
                                top: percent(at.y * 100.),
                                width: px(2),
                                height: px(2),
                                margin: UiRect::all(px(-1)),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                            BackgroundColor(ring_color),
                        ));
                    }
                });
        }
        for slot in 0..BLIPS {
            // A dot for an enemy, an arrowhead for a teammate.
            chart.spawn((
                Blip(slot),
                Node {
                    position_type: PositionType::Absolute,
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(Color::NONE),
                ImageNode::new(art.arrow.clone()).with_color(Color::NONE),
                UiTransform::default(),
                Visibility::Hidden,
            ));
        }
        chart
            .spawn((
                You,
                Node {
                    position_type: PositionType::Absolute,
                    width: px(16),
                    height: px(16),
                    margin: UiRect {
                        left: px(-8),
                        top: px(-8),
                        ..default()
                    },
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                UiTransform::default(),
            ))
            .with_children(|marker| {
                // The cone's apex sits on the arrowhead's centre.
                marker.spawn((
                    ImageNode::new(art.cone),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(8. - CONE_REACH),
                        top: px(8. - CONE_REACH),
                        width: px(2. * CONE_REACH),
                        height: px(2. * CONE_REACH),
                        ..default()
                    },
                ));
                marker.spawn((
                    ImageNode::new(art.arrow).with_color(scene::color(YOU)),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(8. - ARROW / 2.),
                        top: px(8. - ARROW / 2.),
                        width: px(ARROW),
                        height: px(ARROW),
                        ..default()
                    },
                ));
            });
    });
}

/// Where the player sits on the chart, as fractions of its width and
/// height, and the clockwise screen rotation of their heading.
fn place(drawn: &Drawn, feet: Vec3, yaw: f32) -> (Vec2, f32) {
    (
        ((feet.xz() - drawn.min) / drawn.span).clamp(Vec2::ZERO, Vec2::ONE),
        -yaw,
    )
}

// Each part of the panel, apart from the others, for the queries below.
type OnlyPanel = (With<Minimap>, Without<View>, Without<Chart>, Without<You>);
type OnlyView = (With<View>, Without<Minimap>, Without<Chart>, Without<You>);
type OnlyChart = (With<Chart>, Without<Minimap>, Without<View>, Without<You>);
type OnlyYou = (With<You>, Without<Minimap>, Without<View>, Without<Chart>);

#[allow(clippy::too_many_arguments)]
pub(super) fn update(
    map: Res<Range>,
    player: Res<Player>,
    window: Single<&Window>,
    mut drawn: ResMut<Drawn>,
    mut images: ResMut<Assets<Image>>,
    panel: Single<(&mut Visibility, &mut Node, &mut Outline), OnlyPanel>,
    view: Single<&mut Node, OnlyView>,
    chart: Single<(&ImageNode, &mut Node), OnlyChart>,
    you: Single<(&mut Node, &mut UiTransform), OnlyYou>,
    killer: Res<KillerView>,
) {
    let (mut visible, mut frame, mut outline) = panel.into_inner();
    let mut view = view.into_inner();
    let (image, mut node) = chart.into_inner();
    let side = side(window.size());
    let scale_factor = window.scale_factor();
    let key = Some((
        map.3,
        map.4,
        map.0.len(),
        (side * scale_factor).round() as u32,
    ));
    if drawn.key != key {
        drawn.key = key;
        drawn.side = 0.;
        let res = |span: Vec2| resolution(side, scale_factor, span.max_element());
        let Some((size, pixels, min, span)) = draw(&map, res) else {
            drawn.span = Vec2::ZERO;
            visible.set_if_neq(Visibility::Hidden);
            return;
        };
        (drawn.min, drawn.span) = (min, span);
        if let Some(mut target) = images.get_mut(&image.image) {
            *target = Image::new(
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
        }
        visible.set_if_neq(Visibility::Inherited);
    }
    if drawn.span == Vec2::ZERO {
        return;
    }
    let (mut marker, mut transform) = you.into_inner();
    let grow = side / BASE;
    if drawn.side != side {
        drawn.side = side;
        let extent = chart_point(&drawn, drawn.min + drawn.span, side);
        node.width = px(extent.x);
        node.height = px(extent.y);
        view.width = px(side);
        view.height = px(side);
        frame.padding = UiRect::all(px(4. * grow));
        outline.width = px(grow.max(1.));
        transform.scale = Vec2::splat(grow);
    }
    let (feet, yaw) = killer
        .0
        .as_ref()
        .map_or((player.feet, player.yaw), |seen| (seen.feet, seen.yaw));
    let shift = offset(&drawn, feet.xz(), side);
    node.left = px(shift.x);
    node.top = px(shift.y);
    let (at, turn) = place(&drawn, feet, yaw);
    marker.left = percent(at.x * 100.);
    marker.top = percent(at.y * 100.);
    transform.rotation = Rot2::radians(turn);
}

/// Where `zone` sits on the chart as fractions of its width and height:
/// the top-left corner of the ring's bounding square and its size.
fn zone_box(drawn: &Drawn, zone: &net::Objective) -> (Vec2, Vec2) {
    circle_box(drawn, zone.center, zone.radius)
}

/// The bounding square of a circle on the chart, as fractions of its width
/// and height: top-left corner and size.
fn circle_box(drawn: &Drawn, center: Vec2, radius: f32) -> (Vec2, Vec2) {
    let corner = center - Vec2::splat(radius) - drawn.min;
    (corner / drawn.span, Vec2::splat(2. * radius) / drawn.span)
}

/// The minimap as the killer saw it while the killcam replays (#345): where
/// they stood and faced, and their marks. `None` outside a replay.
#[derive(Resource, Default)]
pub struct KillerView(Option<Seen>);

impl KillerView {
    /// Where the followed player stands and how many marks they see.
    #[cfg(test)]
    pub(super) fn seen(&self) -> Option<(Vec3, usize)> {
        self.0.as_ref().map(|s| (s.feet, s.marks.len()))
    }
}

struct Seen {
    feet: Vec3,
    yaw: f32,
    marks: Vec<Mark>,
}

/// The killer's chart from everyone's recorded `poses`: their living
/// teammates, and the enemies the killer or a teammate has a sightline to
/// (`sees`, from their eyes). Sensor contacts and sounds only ever reach the
/// victim's own side, so the replay leaves them out.
fn killer_view(
    poses: &[net::Pose],
    killer: u64,
    team: impl Fn(u64) -> Option<net::Team>,
    sees: impl Fn(&[Vec3], &net::Pose) -> bool,
) -> Option<Seen> {
    let at = poses.iter().find(|p| p.id == killer)?;
    let side = team(killer);
    let friend = |id| id == killer || side.is_some() && team(id) == side;
    let eyes: Vec<Vec3> = poses
        .iter()
        .filter(|p| p.alive() && friend(p.id))
        .map(|p| p.feet + Vec3::Y * p.height * 0.92)
        .collect();
    let mut marks: Vec<Mark> = poses
        .iter()
        .filter(|p| p.id != killer)
        .filter_map(|p| friendly_mark(p, side, team(p.id)))
        .collect();
    marks.extend(
        poses
            .iter()
            .filter(|p| p.alive() && !friend(p.id) && sees(&eyes, p))
            .map(|p| Mark {
                at: p.feet.xz(),
                alpha: 1.,
                exact: true,
                team: None,
                heading: None,
                spot: false,
            }),
    );
    marks.truncate(BLIPS);
    Some(Seen {
        feet: at.feet,
        yaw: at.yaw,
        marks,
    })
}

/// Follows the killer through the killcam replay, and the followed player
/// through a recording being watched (#417), for the minimap.
pub(super) fn follow_killer(
    map: Res<Range>,
    (killcam, watch): (Res<killcam::Killcam>, Res<super::watch::Watch>),
    link: Option<Res<net::Client>>,
    fixed: Res<Time<Fixed>>,
    mut view: ResMut<KillerView>,
) {
    let sees = |eyes: &[Vec3], p: &net::Pose| {
        let enemy = Enemy {
            id: p.id,
            feet: p.feet,
            speed: 0.,
            alive: true,
            shots: None,
        };
        spotted(&map, eyes, &enemy, p.height)
    };
    if let Some((poses, followed)) = watch.followed() {
        view.0 = killer_view(poses, followed, |id| watch.team(id), sees);
        return;
    }
    view.0 = killcam
        .replay
        .as_ref()
        .zip(link.as_deref())
        .and_then(|(replay, link)| {
            let poses = link.recording.at(replay.tick(fixed.overstep_fraction()));
            // The killer's own map showed no one they saw if the mode hides sight.
            let shown = link.enemy_map().sight();
            killer_view(
                &poses,
                replay.killer,
                |id| link.team(id),
                |eyes, p| shown && sees(eyes, p),
            )
        });
}

/// Rings the range of each of your side's motion sensors with dots (#359).
/// Enemy sensors, offline play, the killcam and a map without a chart show
/// none.
pub(super) fn sensor_rings(
    link: Option<Res<net::Client>>,
    drawn: Res<Drawn>,
    killer: Res<KillerView>,
    mut rings: Query<(&SensorRing, &mut Node, &mut Visibility)>,
) {
    let ours = link
        .as_deref()
        .filter(|_| drawn.span != Vec2::ZERO && killer.0.is_none())
        .map_or(&[][..], |l| &l.own_sensors[..]);
    for (ring, mut node, mut visible) in &mut rings {
        let Some(sensor) = ours.get(ring.0) else {
            visible.set_if_neq(Visibility::Hidden);
            continue;
        };
        let (at, size) = circle_box(&drawn, sensor.xz(), sim::SENSOR_RADIUS);
        node.left = percent(at.x * 100.);
        node.top = percent(at.y * 100.);
        node.width = percent(size.x * 100.);
        node.height = percent(size.y * 100.);
        visible.set_if_neq(Visibility::Inherited);
    }
}

/// The zone to ring for a match in `mode`, once a chart is drawn.
fn objective_on_chart(mode: Option<net::GameMode>, drawn: &Drawn) -> Option<net::Objective> {
    mode.and_then(net::GameMode::objective)
        .filter(|_| drawn.span != Vec2::ZERO)
}

/// Rings the current mode's objective zone on the chart (#268). Modes
/// without one, offline play and a map without a chart show none.
pub(super) fn zones(
    link: Option<Res<net::Client>>,
    drawn: Res<Drawn>,
    mut rings: Query<(&Zone, &mut Node, &mut Visibility)>,
) {
    let mode = link.as_deref().and_then(|l| l.game()).map(|game| game.mode);
    let objective = objective_on_chart(mode, &drawn);
    for (zone, mut node, mut visible) in &mut rings {
        let Some(objective) = objective.filter(|o| o.kind == zone.0) else {
            visible.set_if_neq(Visibility::Hidden);
            continue;
        };
        let (at, size) = zone_box(&drawn, &objective);
        node.left = percent(at.x * 100.);
        node.top = percent(at.y * 100.);
        node.width = percent(size.x * 100.);
        node.height = percent(size.y * 100.);
        visible.set_if_neq(Visibility::Inherited);
    }
}

/// What you and your team know about each enemy.
#[derive(Resource, Default)]
pub(super) struct Contacts {
    tracks: HashMap<u64, Track>,
    scanned: f32,
    team: Option<net::Team>,
    /// Which enemies the server lets the map show.
    mode: EnemyMap,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Mark {
    at: Vec2,
    alpha: f32,
    exact: bool,
    team: Option<net::Team>,
    /// A teammate's yaw: they show as an arrowhead that faces it.
    heading: Option<f32>,
    /// A binocular mark (#680): an amber diamond.
    spot: bool,
}

impl Mark {
    fn color(self) -> Color {
        self.team
            .map_or_else(|| scene::color(hud_style::ALERT_RED), match_hud::team_color)
            .with_alpha(self.alpha)
    }
}

/// How a blip draws a mark on a panel `side` pixels wide: an enemy as a
/// round dot, a teammate as an arrowhead turned to their heading.
struct BlipLook {
    size: f32,
    round: bool,
    dot: Color,
    arrow: Color,
    /// Clockwise screen rotation, as for the player's own marker.
    turn: f32,
}

fn blip_look(mark: &Mark, side: f32) -> BlipLook {
    let grow = side / BASE;
    if mark.spot {
        return BlipLook {
            size: 8. * grow,
            round: false,
            dot: scene::color(hud_style::WARN_AMBER).with_alpha(mark.alpha),
            arrow: Color::NONE,
            turn: std::f32::consts::FRAC_PI_4,
        };
    }
    match mark.heading {
        Some(yaw) => BlipLook {
            size: MATE_ARROW * grow,
            round: false,
            dot: Color::NONE,
            arrow: mark.color(),
            turn: -yaw,
        },
        None => BlipLook {
            size: if mark.exact { 6. } else { 12. } * grow,
            round: true,
            dot: mark.color(),
            arrow: Color::NONE,
            turn: 0.,
        },
    }
}

impl Contacts {
    fn observe(
        &mut self,
        now: f32,
        listeners: &[Vec3],
        enemies: &[Enemy],
        sees: impl FnMut(&Enemy) -> bool,
    ) {
        radar::observe(&mut self.tracks, now, listeners, enemies, sees);
    }
    fn marks(&self, now: f32) -> Vec<Mark> {
        radar::marks(&self.tracks, now, self.mode)
            .into_iter()
            .map(|b| Mark {
                at: b.at,
                alpha: b.alpha,
                exact: b.exact,
                team: None,
                heading: None,
                spot: false,
            })
            .collect()
    }
}

/// Live teammate locations come straight from the latest remote poses.
fn friendly_mark(
    pose: &net::Pose,
    mine: Option<net::Team>,
    team: Option<net::Team>,
) -> Option<Mark> {
    if pose.alive() && mine.is_some() && mine == team {
        Some(Mark {
            at: pose.feet.xz(),
            alpha: 1.,
            exact: true,
            team,
            heading: Some(pose.yaw),
            spot: false,
        })
    } else {
        None
    }
}

/// A spot you or a teammate marked through binoculars (#680).
fn spot_mark(at: Vec3) -> Mark {
    Mark {
        at: at.xz(),
        alpha: 1.,
        exact: true,
        team: None,
        heading: None,
        spot: true,
    }
}

/// Enemies your side's motion sensors pick up (#209): a sprinter as an
/// exact dot, a walker as a faint, larger blip on the square they are in.
fn sensor_mark(contact: &net::Contact) -> Mark {
    let clear = contact.reading == sim::Reading::Clear;
    Mark {
        at: contact.pos.xz(),
        alpha: if clear { 1. } else { 0.35 },
        exact: clear,
        team: None,
        heading: None,
        spot: false,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn contacts(
    map: Res<Range>,
    player: Res<Player>,
    link: Option<Res<net::Client>>,
    flashes: Res<muzzle_flash::MuzzleFlashes>,
    time: Res<Time>,
    drawn: Res<Drawn>,
    killer: Res<KillerView>,
    glasses: Res<binoculars::Binoculars>,
    mut contacts: ResMut<Contacts>,
    mut blips: Query<(
        &Blip,
        &mut Node,
        &mut BackgroundColor,
        &mut ImageNode,
        &mut UiTransform,
        &mut Visibility,
    )>,
) {
    let now = time.elapsed_secs();
    let mut marks = vec![];
    if killer.0.is_none() {
        marks.extend(glasses.marks.iter().copied().map(spot_mark));
        marks.truncate(BLIPS / 2);
    }
    if let Some(seen) = &killer.0 {
        marks.extend_from_slice(&seen.marks);
    } else if let Some(link) = link
        .as_deref()
        .filter(|l| l.error.is_none() && !l.retrying())
    {
        let mine = link.game().and_then(|_| link.team(link.id));
        let friend = |id| mine.is_some() && link.team(id) == mine;
        contacts.mode = link.enemy_map();
        if contacts.team != mine {
            contacts.tracks.clear();
            contacts.team = mine;
        }
        // Never display stale red contacts for a dead, disconnected or newly friendly player.
        contacts.tracks.retain(|id, _| {
            !friend(*id)
                && link
                    .others
                    .iter()
                    .any(|pose| pose.id == *id && pose.alive())
        });
        marks.extend(
            link.others
                .iter()
                .filter_map(|pose| friendly_mark(pose, mine, link.team(pose.id))),
        );
        if contacts.mode.sensors() {
            marks.extend(link.contacts.iter().map(sensor_mark));
        }
        if now - contacts.scanned >= SCAN {
            contacts.scanned = now;
            let mut eyes = vec![];
            let mut listeners = vec![];
            if player.health.hp > 0 {
                eyes.push(player.eye());
                listeners.push(player.feet);
            }
            let mut enemies = vec![];
            let mut heights = HashMap::new();
            for pose in &link.others {
                if friend(pose.id) {
                    if pose.alive() {
                        eyes.push(pose.feet + Vec3::Y * pose.height * 0.92);
                        listeners.push(pose.feet);
                    }
                    continue;
                }
                heights.insert(pose.id, pose.height);
                enemies.push(Enemy {
                    id: pose.id,
                    feet: pose.feet,
                    speed: pose.speed.xz().length(),
                    alive: pose.alive(),
                    shots: flashes.remotes.get(&pose.id).map(|f| f.shots()),
                });
            }
            contacts.observe(now, &listeners, &enemies, |e| {
                spotted(&map, &eyes, e, heights[&e.id])
            });
        }
        marks.extend(contacts.marks(now));
    } else {
        contacts.tracks.clear();
        contacts.team = None;
    }
    if drawn.span == Vec2::ZERO {
        marks.clear();
    }
    for (blip, mut node, mut color, mut arrow, mut turn, mut visible) in &mut blips {
        let Some(mark) = marks.get(blip.0) else {
            visible.set_if_neq(Visibility::Hidden);
            continue;
        };
        let at = ((mark.at - drawn.min) / drawn.span).clamp(Vec2::ZERO, Vec2::ONE);
        let look = blip_look(mark, drawn.side);
        node.left = percent(at.x * 100.);
        node.top = percent(at.y * 100.);
        node.width = px(look.size);
        node.height = px(look.size);
        node.margin = UiRect {
            left: px(-look.size / 2.),
            top: px(-look.size / 2.),
            ..default()
        };
        node.border_radius = if look.round {
            BorderRadius::MAX
        } else {
            BorderRadius::ZERO
        };
        color.0 = look.dot;
        arrow.color = look.arrow;
        turn.rotation = Rot2::radians(look.turn);
        visible.set_if_neq(Visibility::Inherited);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_killcam_chart_follows_the_killer_and_shows_what_their_side_saw() {
        use net::Team::{Blue, Gold};
        let soldier = |id, x: f32, hp| net::Pose {
            id,
            hp,
            feet: vec3(x, 0., 0.),
            yaw: id as f32,
            ..net::Pose::of(id, &Player::default())
        };
        // Killer 2 (Gold) with teammate 3 and a dead teammate 4; Blue
        // victim 1, Blue 5 in sight and Blue 6 behind a wall.
        let poses = [
            soldier(1, 0., 0),
            soldier(2, 10., 100),
            soldier(3, 20., 100),
            soldier(4, 30., 0),
            soldier(5, 40., 100),
            soldier(6, 50., 100),
        ];
        let team = |id| Some(if [2, 3, 4].contains(&id) { Gold } else { Blue });
        let sees = |eyes: &[Vec3], p: &net::Pose| {
            assert_eq!(eyes.len(), 2, "the killer's and one living teammate's");
            p.id != 6
        };
        let seen = killer_view(&poses, 2, team, sees).unwrap();
        assert_eq!((seen.feet.x, seen.yaw), (10., 2.));
        let dots: Vec<_> = seen.marks.iter().map(|m| (m.at.x, m.team)).collect();
        assert_eq!(dots, [(20., Some(Gold)), (40., None)]);

        assert!(
            killer_view(&poses, 9, team, sees).is_none(),
            "no killer pose"
        );
    }

    #[test]
    fn a_deathmatch_killcam_shows_everyone_the_killer_sees_as_an_enemy() {
        let soldier = |id, x: f32| net::Pose {
            id,
            feet: vec3(x, 0., 0.),
            ..net::Pose::of(id, &Player::default())
        };
        let poses = [soldier(1, 0.), soldier(2, 10.), soldier(3, 20.)];
        let seen = killer_view(&poses, 2, |_| None, |eyes, _| eyes.len() == 1).unwrap();
        let dots: Vec<_> = seen.marks.iter().map(|m| (m.at.x, m.team)).collect();
        assert_eq!(dots, [(0., None), (20., None)]);
    }

    #[test]
    fn own_marker_is_yellow_and_stands_out() {
        let rgb = |c: u32| [(c >> 16) as f32, (c >> 8 & 0xff) as f32, (c & 0xff) as f32];
        let [r, g, b] = rgb(YOU);
        assert!(r > 230. && g > 220. && b < 80., "not yellow");
        let structure = STRUCTURE.map(f32::from);
        for other in [
            [structure[0], structure[1], structure[2]],
            rgb(hud_style::TEXT_PRIMARY),
            rgb(match_hud::GOLD),
            rgb(match_hud::BLUE),
            rgb(hud_style::ALERT_RED),
        ] {
            let distance =
                ((r - other[0]).powi(2) + (g - other[1]).powi(2) + (b - other[2]).powi(2)).sqrt();
            assert!(distance > 60., "{other:?} too close to the own marker");
        }
    }

    #[test]
    fn layers_follow_name_and_height() {
        assert_eq!(chart::layer("ground", -1., 1., 9e4), Layer::Ground);
        assert_eq!(chart::layer("trunk", 0., 6., 0.1), Layer::Tree);
        assert_eq!(chart::layer("brick", 0., 3., 40.), Layer::Structure);
        assert_eq!(chart::layer("roof", 5.2, 0.3, 700.), Layer::Structure);
        assert_eq!(
            chart::layer("wall", 8., 29., 1e4),
            Layer::Low,
            "hillside block"
        );
        assert_eq!(chart::layer("step", 0., 0.4, 2.), Layer::Low);
        assert_eq!(chart::layer("stone", 0., 0.01, 30.), Layer::Ground);
    }

    #[test]
    fn rotated_box_projects_to_its_turned_footprint() {
        let size = vec3(4., 2., 0.2);
        let (flat, _, height) = chart::footprint(&Transform::IDENTITY, size);
        assert!(chart::covers(&flat, vec2(1.9, 0.), 0.));
        assert!(!chart::covers(&flat, vec2(0., 1.), 0.));
        assert!((height - 2.).abs() < 1e-5);
        assert!((chart::area(&flat) - 0.8).abs() < 1e-4);
        let turn = Transform::from_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
        let (turned, _, _) = chart::footprint(&turn, size);
        assert!(chart::covers(&turned, vec2(0., 1.9), 0.));
        assert!(!chart::covers(&turned, vec2(1.9, 0.), 0.));
        assert!(
            chart::covers(&turned, vec2(0.3, 0.), 0.25),
            "thin walls grow to a texel"
        );
    }

    #[test]
    fn every_shipped_map_draws_an_outlined_chart() {
        for level in [Level::Range, Level::Embassy, Level::Castle] {
            let (size, pixels, _, span) = draw(&level.build(), |_| 256).expect("map draws");
            assert_eq!(size.max_element(), 256, "{level:?}");
            assert!(span.min_element() > 20., "{level:?}");
            let count = |rgba: [u8; 4]| pixels.chunks_exact(4).filter(|p| *p == rgba).count();
            assert!(count(OUTLINE) > 0 && count(GROUND) > 0, "{level:?}");
            assert!(count(STRUCTURE) > 50, "{level:?} shows its structures");
        }
    }

    fn shipped(slug: &str) -> Range {
        let bytes = std::fs::read(format!("assets/maps/{slug}.map.json")).unwrap();
        serde_json::from_slice::<sim::maps::MapFile>(&bytes)
            .unwrap()
            .to_range(sim::maps::level_for_slug(slug))
            .unwrap()
    }

    #[test]
    fn every_shipped_chart_covers_where_players_start_and_ends_at_a_fence() {
        for (slug, fenced) in [
            ("range", None),
            ("embassy", None),
            ("castle", None),
            ("oasis", Some(100.)),
            ("temple", Some(75.)),
            ("waldau", Some(75.)),
        ] {
            let map = shipped(slug);
            let (_, _, min, span) = draw(&map, |_| 256).unwrap();
            for spawn in map.5.spawns.iter().chain(&map.5.fallback_spawns) {
                let at = Vec2::from_array(*spawn);
                assert!(
                    at.cmpge(min).all() && at.cmple(min + span).all(),
                    "{slug}: spawn {at} off the chart {min}..{}",
                    min + span
                );
            }
            if let Some(half) = fenced {
                // The square inside the invisible walls, plus the margin.
                let pad = 2. * half * chart::PAD;
                assert!(
                    (min + half + pad).length() < 0.6 && (span - 2. * (half + pad)).length() < 1.2,
                    "{slug}: chart {min} + {span} is not the fence"
                );
            }
        }
    }

    #[test]
    fn out_in_the_oasis_dunes_the_view_follows_the_player_to_the_fence() {
        // Issue #869: 20 m east of the last building, the chart ended at
        // the village, so the marker stuck to its edge and the view stopped.
        let map = shipped("oasis");
        let (size, pixels, min, span) = draw(&map, |_| 512).unwrap();
        let side = BASE;
        let drawn = Drawn {
            key: None,
            min,
            span,
            side,
        };
        let feet = vec2(74.75, -14.97);
        let (at, _) = place(&drawn, feet.extend(0.99).xzy(), 0.);
        assert!(
            (min + at * span).distance(feet) < 0.01,
            "the marker is where the player stands, not {}",
            min + at * span
        );
        let on_view = |world: Vec2| chart_point(&drawn, world, side) + offset(&drawn, feet, side);
        let you = on_view(feet);
        let fence = on_view(vec2(100., feet.y));
        assert!(
            you.x < 0.9 * side && fence.x > you.x && fence.x <= side,
            "the player at {you} and the fence at {fence} are both in view"
        );
        // Ten metres further east the view slides along until the fence
        // reaches the panel's edge.
        let further = offset(&drawn, feet + vec2(10., 0.), side) - offset(&drawn, feet, side);
        assert!(further.x <= 0., "{further}");
        let edge = offset(&drawn, vec2(99., feet.y), side);
        assert!(
            (chart_point(&drawn, vec2(100., 0.), side).x + edge.x - side).abs() < 0.05 * side,
            "at the fence the panel ends near it"
        );
        // The fenced square is ground, outlined at the fence.
        let texel = |world: Vec2| {
            let cell = ((world - min) / span.max_element() * size.max_element() as f32).as_uvec2();
            let i = ((cell.y * size.x + cell.x) * 4) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
        };
        assert_eq!(texel(vec2(90., -40.)), GROUND, "open sand");
        let row: Vec<_> = (0..1000)
            .map(|i| texel(vec2(95. + i as f32 * 0.01, -40.)))
            .collect();
        let last = row.iter().rposition(|t| t[3] > 0).unwrap();
        assert_eq!(row[last], OUTLINE, "the fence is outlined");
        assert!(
            (95. + last as f32 * 0.01 - 100.).abs() < 0.6,
            "outline at {}",
            95. + last as f32 * 0.01
        );
    }

    fn enemy(feet: Vec3, speed: f32, shots: u32) -> Enemy {
        Enemy {
            id: 7,
            feet,
            speed,
            alive: true,
            shots: Some(shots),
        }
    }

    #[test]
    fn living_friends_on_either_team_follow_the_latest_pose_without_detection() {
        let mut pose = net::Pose {
            id: 2,
            stride: 0.,
            speed: Vec3::ZERO,
            hp: 100,
            feet: vec3(100., 0., -50.),
            height: 1.75,
            yaw: 0.,
            pitch: 0.,
            lean: 0.,
            jumped: false,
            shuffle: false,
            reload: 0.,
            ammo: 0,
            recoil: 0.,
            aiming: false,
            glasses: false,
        };
        let red = scene::color(hud_style::ALERT_RED);
        for (mine, opponent) in [
            (net::Team::Gold, net::Team::Blue),
            (net::Team::Blue, net::Team::Gold),
        ] {
            let mine = Some(mine);
            let mark = friendly_mark(&pose, mine, mine).unwrap();
            assert_eq!(mark.at, pose.feet.xz());
            assert_ne!(mark.color(), red);
            assert!(friendly_mark(&pose, mine, Some(opponent)).is_none());
            assert!(friendly_mark(&pose, None, None).is_none());
            pose.feet += Vec3::X;
            assert_eq!(friendly_mark(&pose, mine, mine).unwrap().at, pose.feet.xz());
            pose.hp = 0;
            assert!(friendly_mark(&pose, mine, mine).is_none());
            pose.hp = 100;
            assert!(friendly_mark(&pose, mine, mine).is_some());
        }
        let mut intel = Contacts::default();
        intel.observe(0., &[], &[enemy(pose.feet, 0., 0)], |_| true);
        assert_eq!(intel.marks(0.)[0].color(), red);
    }

    #[test]
    fn spotted_enemies_hold_then_fade_where_last_seen() {
        let mut intel = Contacts::default();
        let far = vec3(80., 0., 0.);
        intel.observe(0., &[Vec3::ZERO], &[enemy(far, 0., 0)], |_| true);
        intel.observe(1., &[Vec3::ZERO], &[enemy(far + Vec3::X, 0., 0)], |_| false);
        let at = |t| intel.marks(t).first().copied();
        assert_eq!(at(1.).unwrap().at, far.xz(), "marked where last seen");
        assert!(at(1.).unwrap().exact);
        assert_eq!(at(5.).unwrap().alpha, 1.);
        assert!((at(6.5).unwrap().alpha - 0.5).abs() < 1e-5);
        assert_eq!(at(8.), None);
    }

    #[test]
    fn unseen_enemies_are_heard_by_gait_and_gunfire() {
        let heard = |distance: f32, speed: f32, fired: bool| {
            let mut intel = Contacts::default();
            let feet = vec3(0., 0., -distance);
            intel.observe(0., &[Vec3::ZERO], &[enemy(feet, speed, 0)], |_| false);
            let after = enemy(feet, speed, u32::from(fired));
            intel.observe(0.1, &[Vec3::ZERO], &[after], |_| false);
            intel
                .marks(0.1)
                .first()
                .map(|m| (m.exact, m.at.distance(feet.xz())))
        };
        assert_eq!(heard(9., 0., false), None, "standing still is silent");
        let (exact, off) = heard(9., 3., false).expect("walking within 10 m");
        assert!(!exact && off <= 10. * VAGUE);
        assert_eq!(heard(12., 3., false), None);
        assert!(heard(19., 6., false).is_some(), "sprinting within 20 m");
        assert_eq!(heard(22., 6., false), None);
        assert!(heard(49., 0., true).is_some(), "firing within 50 m");
        assert_eq!(heard(52., 0., true), None);
    }

    #[test]
    fn the_admins_mode_limits_seen_and_heard_blips() {
        let feet = vec3(5., 0., 0.);
        let shown = |seen: bool| {
            let mut intel = Contacts::default();
            intel.observe(0., &[Vec3::ZERO], &[enemy(feet, 3., 0)], |_| seen);
            ["all", "los+noise", "los", "noise", "sensor", "off"].map(|words| {
                intel.mode = EnemyMap::parse(words).unwrap();
                intel.marks(0.1).len()
            })
        };
        assert_eq!(shown(true), [1, 1, 1, 1, 0, 0], "walking in plain view");
        assert_eq!(shown(false), [1, 1, 0, 1, 0, 0], "heard behind a wall");
        // Every combination survives its command and its label.
        for bits in 0..8 {
            let mode = radar::Sense::ALL
                .into_iter()
                .enumerate()
                .filter(|(i, _)| bits >> i & 1 == 1)
                .fold(EnemyMap::OFF, |map, (_, sense)| map.toggled(sense));
            assert_eq!(EnemyMap::parse(&mode.slug()), Some(mode));
            assert_eq!(EnemyMap::parse(&mode.label()), Some(mode));
            assert_eq!(mode.sensors(), bits & 4 != 0);
        }
        assert_eq!(EnemyMap::parse("sensors only"), EnemyMap::parse("sensor"));
        assert_eq!(EnemyMap::parse("radar"), None);
        assert_eq!(EnemyMap::parse(""), None);
    }

    #[test]
    fn a_teammate_hears_for_the_team_and_heard_blips_fade() {
        let mut intel = Contacts::default();
        let feet = vec3(100., 0., 0.);
        let team = [Vec3::ZERO, vec3(95., 0., 0.)];
        intel.observe(0., &team, &[enemy(feet, 3., 0)], |_| false);
        assert!((intel.marks(1.)[0].alpha - 0.3).abs() < 1e-5);
        assert!(intel.marks(2.).is_empty());
    }

    #[test]
    fn sensor_contacts_show_sprinters_exactly_and_walkers_faintly() {
        let clear = sensor_mark(&net::Contact {
            pos: vec3(3., 0., -4.),
            reading: sim::Reading::Clear,
        });
        let faint = sensor_mark(&net::Contact {
            pos: vec3(6., 0., 2.),
            reading: sim::Reading::Faint,
        });
        assert_eq!(
            (clear.at, clear.exact, clear.alpha),
            (vec2(3., -4.), true, 1.)
        );
        assert_eq!((faint.at, faint.exact), (vec2(6., 2.), false));
        assert!(faint.alpha < 0.5);
        // Both are enemy red, not a team colour.
        assert_eq!(clear.color(), scene::color(hud_style::ALERT_RED));
    }

    #[test]
    fn objective_modes_ring_their_zone_where_the_server_scores_it() {
        use net::{GameMode, ObjectiveKind};
        let drawn = Drawn {
            key: None,
            min: vec2(-50., -40.),
            span: vec2(100., 80.),
            side: BASE,
        };
        let kind = |mode| objective_on_chart(Some(mode), &drawn).map(|o| o.kind);
        assert_eq!(kind(GameMode::Capture), Some(ObjectiveKind::Capture));
        assert_eq!(
            kind(GameMode::SearchAndDestroy),
            Some(ObjectiveKind::BombSite)
        );
        for mode in [GameMode::Deathmatch, GameMode::Team, GameMode::Elimination] {
            assert_eq!(kind(mode), None, "{mode:?} has no zone");
        }
        assert_eq!(objective_on_chart(None, &drawn), None, "offline");
        let blank = Drawn::default();
        assert_eq!(objective_on_chart(Some(GameMode::Capture), &blank), None);

        // The ring's square spans the zone's diameter around the centre the
        // server checks, 4.5 m from the middle of the map.
        let zone = GameMode::Capture.objective().unwrap();
        let (at, size) = zone_box(&drawn, &zone);
        let middle = at + size / 2.;
        assert!(middle.abs_diff_eq(vec2(0.5, 0.5), 1e-5), "{middle}");
        assert!(size.abs_diff_eq(vec2(9. / 100., 9. / 80.), 1e-5), "{size}");
        // Stand on the ring's edge: the server counts it as inside.
        let edge = zone.center + vec2(zone.radius, 0.);
        assert!(zone.contains(vec3(edge.x, 0., edge.y)));
        assert!(!zone.contains(vec3(edge.x + 0.1, 0., edge.y)));
        // That edge lands on the ring's right side on the chart.
        let fraction =
            chart_point(&drawn, edge, BASE) / (drawn.span * scale(BASE, drawn.span.max_element()));
        assert!((fraction.x - (at.x + size.x)).abs() < 1e-5, "{fraction}");
    }

    #[test]
    fn a_sensor_ring_passes_through_every_point_at_the_sensor_radius() {
        let drawn = Drawn {
            min: vec2(-80., -60.),
            span: vec2(200., 150.),
            ..default()
        };
        let sensor = vec3(10., 0.1, -20.);
        let (corner, size) = circle_box(&drawn, sensor.xz(), sim::SENSOR_RADIUS);
        // Chart fractions of a world point.
        let on_chart = |world: Vec2| (world - drawn.min) / drawn.span;
        for i in 0..RING_DOTS {
            let dot = corner + size * ring_dot(i);
            let turn = std::f32::consts::TAU * i as f32 / RING_DOTS as f32;
            let edge = sensor.xz() + sim::SENSOR_RADIUS * Vec2::from_angle(turn);
            assert!(dot.distance(on_chart(edge)) < 1e-5, "dot {i}");
        }
        // The dots are spread evenly, close enough to read as a circle.
        let gap = ring_dot(0).distance(ring_dot(1));
        assert!((gap - ring_dot(5).distance(ring_dot(6))).abs() < 1e-5);
        assert!(gap < 0.12, "{gap}");
    }

    #[test]
    fn the_chart_carries_both_rings_hidden_until_a_match_needs_one() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<Drawn>()
            .init_resource::<KillerView>()
            .add_systems(
                Startup,
                |mut commands: Commands, mut images: ResMut<Assets<Image>>| {
                    commands.spawn(Node::default()).with_children(|column| {
                        spawn(column, &mut images);
                    });
                },
            )
            .add_systems(Update, (zones, sensor_rings));
        app.update();
        let world = app.world_mut();
        let mut dotted = world.query::<(&SensorRing, &Visibility, &Children)>();
        let sensors: Vec<_> = dotted
            .iter(world)
            .map(|(r, v, dots)| (r.0, *v, dots.len()))
            .collect();
        assert_eq!(
            sensors,
            (0..SENSOR_RINGS)
                .map(|slot| (slot, Visibility::Hidden, RING_DOTS))
                .collect::<Vec<_>>(),
            "a dotted ring for each sensor a snapshot can carry, hidden offline"
        );
        let mut rings = world.query::<(&Zone, &Visibility)>();
        let kinds: Vec<_> = rings.iter(world).map(|(z, v)| (z.0, *v)).collect();
        assert_eq!(
            kinds,
            [
                (net::ObjectiveKind::Capture, Visibility::Hidden),
                (net::ObjectiveKind::BombSite, Visibility::Hidden),
            ],
            "offline play rings nothing"
        );
    }

    #[test]
    fn dead_enemies_drop_off_the_map() {
        let mut intel = Contacts::default();
        intel.observe(0., &[Vec3::ZERO], &[enemy(Vec3::X, 3., 0)], |_| true);
        let mut down = enemy(Vec3::X, 0., 0);
        down.alive = false;
        intel.observe(0.1, &[Vec3::ZERO], &[down], |_| true);
        assert!(intel.marks(0.1).is_empty());
        intel.observe(0.2, &[Vec3::ZERO], &[], |_| true);
        assert!(intel.tracks.is_empty());
    }

    #[test]
    fn heading_points_up_the_chart_when_facing_north() {
        let drawn = Drawn {
            key: None,
            min: vec2(-10., -10.),
            span: vec2(20., 40.),
            side: BASE,
        };
        let (at, turn) = place(&drawn, vec3(0., 0., 10.), 0.);
        assert_eq!(at, vec2(0.5, 0.5));
        assert_eq!(turn, 0.);
        let (edge, _) = place(&drawn, vec3(99., 0., -99.), 0.);
        assert_eq!(edge, vec2(1., 0.));
    }

    /// Alpha of the image texel nearest `p`, a point in [-1, 1]² with y up.
    fn alpha_at(image: &Image, p: Vec2) -> u8 {
        let res = image.width() as f32;
        let x = ((p.x + 1.) / 2. * res).min(res - 1.) as usize;
        let y = ((1. - p.y) / 2. * res).min(res - 1.) as usize;
        image.data.as_ref().unwrap()[(y * res as usize + x) * 4 + 3]
    }

    #[test]
    fn the_arrowhead_points_up_with_a_notched_back_and_a_dark_rim() {
        let arrow = arrow_image();
        let at = |x, y| alpha_at(&arrow, vec2(x, y));
        assert_eq!(at(0., 0.3), 255, "solid body");
        assert!(at(0., 0.8) > 0, "the point reaches the top");
        assert_eq!(at(0., -0.7), 0, "the notch is open");
        assert!(at(-0.6, -0.75) > 0 && at(0.6, -0.75) > 0, "both barbs");
        assert_eq!(at(-0.6, 0.6), 0, "clear beside the point");
        assert_eq!(at(0., -0.95), 0, "clear behind the barbs");
        // A tint colours the white body; the rim stays dark against any map.
        let texel = |p: Vec2| {
            let res = arrow.width() as f32;
            let x = ((p.x + 1.) / 2. * res) as usize;
            let y = ((1. - p.y) / 2. * res) as usize;
            let i = (y * res as usize + x) * 4;
            arrow.data.as_ref().unwrap()[i]
        };
        assert_eq!(texel(vec2(0., 0.2)), 255);
        assert!(texel(vec2(-0.66, -0.8)) < 60, "rim at the barb");
    }

    #[test]
    fn the_view_cone_opens_ahead_with_clear_edges_and_fades_out() {
        let cone = cone_image();
        let at = |p: Vec2| alpha_at(&cone, p);
        let ray = |angle: f32, reach: f32| reach * vec2(angle.sin(), angle.cos());
        assert!(at(ray(0., 0.2)) > 80, "plain to see ahead");
        assert!(at(ray(0., 0.2)) > at(ray(0., 0.8)), "fades with distance");
        assert_eq!(at(ray(0., -0.4)), 0, "nothing behind");
        let half = CONE_HALF_ANGLE;
        assert_eq!(at(ray(half + 0.1, 0.4)), 0, "nothing past the edge");
        assert_eq!(at(ray(-half - 0.1, 0.4)), 0, "on either side");
        assert!(
            at(ray(half - 0.03, 0.6)) > at(ray(half - 0.3, 0.6)),
            "the edge is brighter than the fill"
        );
        // About the game's horizontal field of view at 16:9.
        assert!((80f32..100.).contains(&(2. * half).to_degrees()));
    }

    #[test]
    fn teammates_show_as_arrowheads_facing_their_heading_and_enemies_as_dots() {
        let mate = net::Pose {
            yaw: 1.2,
            feet: vec3(4., 0., -3.),
            ..net::Pose::of(7, &Player::default())
        };
        let gold = Some(net::Team::Gold);
        let mark = friendly_mark(&mate, gold, gold).unwrap();
        assert_eq!(mark.heading, Some(1.2));
        let look = blip_look(&mark, 2. * BASE);
        assert!(!look.round);
        assert_eq!(look.size, 2. * MATE_ARROW);
        assert_eq!(look.dot, Color::NONE);
        assert_eq!(look.arrow, match_hud::team_color(net::Team::Gold));
        // The same turn as the player's own marker at that yaw.
        let drawn = Drawn {
            key: None,
            min: vec2(-10., -10.),
            span: vec2(20., 20.),
            side: BASE,
        };
        assert_eq!(look.turn, place(&drawn, mate.feet, mate.yaw).1);
        // Enemies stay round dots that never turn.
        let enemy = Mark {
            at: Vec2::ZERO,
            alpha: 1.,
            exact: true,
            team: None,
            heading: None,
            spot: false,
        };
        let look = blip_look(&enemy, BASE);
        assert!(look.round);
        assert_eq!((look.size, look.turn), (6., 0.));
        assert_eq!(look.arrow, Color::NONE);
        // A teammate in a killcam replay faces the recorded way too.
        let seen = killer_view(
            &[mate, net::Pose::of(8, &Player::default())],
            8,
            |_| gold,
            |_, _| false,
        )
        .unwrap();
        assert_eq!(seen.marks[0].heading, Some(1.2));
    }

    #[test]
    fn the_panel_follows_the_shorter_window_side_within_bounds() {
        assert_eq!(side(vec2(1920., 1080.)), BASE);
        assert_eq!(side(vec2(1080., 1920.)), BASE, "portrait uses the width");
        assert_eq!(side(vec2(3840., 2160.)), 2. * BASE);
        assert_eq!(side(vec2(800., 600.)), SIDE.0, "never too small to read");
        assert_eq!(side(vec2(7680., 4320.)), SIDE.1, "never swallows the view");
        // A 150 m chart fills the panel: one texel per pixel.
        assert_eq!(resolution(BASE, 1., VIEW), 264);
        assert_eq!(
            resolution(BASE, 2., VIEW),
            528,
            "one texel per Retina pixel"
        );
        assert_eq!(resolution(BASE, 1., 300.), 528, "a larger map, more texels");
        assert_eq!(resolution(SIDE.1, 4., 2000.), RES.1);
        assert_eq!(
            resolution(BASE, 1., 10.),
            264,
            "a tiny map fills the panel too (#504)"
        );
    }

    #[test]
    fn the_view_is_centred_on_the_player_and_spans_its_radius_each_way() {
        for (level, side) in [
            (Level::Range, BASE),
            (Level::Embassy, 2. * BASE),
            (Level::Castle, SIDE.0),
        ] {
            let (_, _, min, span) = draw(&level.build(), |_| 256).unwrap();
            let drawn = Drawn {
                key: None,
                min,
                span,
                side,
            };
            let feet = min + span / 2.;
            let on_view =
                |world: Vec2| chart_point(&drawn, world, side) + offset(&drawn, feet, side);
            let centre = Vec2::splat(side / 2.);
            assert!(on_view(feet).distance(centre) < 1e-3, "{level:?}");
            // A landmark `d` metres away sits `d / radius` of the way to the
            // edge.
            let r = radius(span.max_element());
            let d = (0.45 * span.min_element()).min(r);
            let east = on_view(feet + vec2(d, 0.)) - centre;
            let north = on_view(feet - vec2(0., d)) - centre;
            let reach = d / r * side / 2.;
            assert!((east - vec2(reach, 0.)).length() < 1e-2, "{level:?} {east}");
            assert!(
                (north - vec2(0., -reach)).length() < 1e-2,
                "{level:?} {north}"
            );
        }
        // A short axis stays centred while the longer one scrolls to either edge.
        let span = vec2(520., 35.);
        let drawn = Drawn {
            key: None,
            min: Vec2::ZERO,
            span,
            side: BASE,
        };
        let px = scale(BASE, span.x);
        let middle = BASE / 2. - span.y / 2. * px;
        let left = offset(&drawn, vec2(10., 5.), BASE);
        let right = offset(&drawn, vec2(510., 30.), BASE);
        assert!(left.distance(vec2(0., middle)) < 1e-3, "{left}");
        assert!(
            right.distance(vec2(BASE - span.x * px, middle)) < 1e-3,
            "{right}"
        );
    }

    #[test]
    fn larger_maps_zoom_out_to_forty_percent_of_their_longer_side() {
        // Chart spans carry a 2% margin on each side of the map.
        let view = |width: f32| 2. * radius(width * (1. + 2. * chart::PAD));
        assert!((view(300.) - 150.).abs() < 1e-3, "{}", view(300.));
        assert!((view(375.) - 150.).abs() < 1e-3, "the threshold");
        assert!((view(500.) - 200.).abs() < 1e-3, "{}", view(500.));
        assert!((view(1000.) - 400.).abs() < 1e-3);
        // A map under 150 m fills the panel, its chart margin included.
        let fill = |width: f32| width * (1. + 2. * chart::PAD);
        assert!((view(60.) - fill(60.)).abs() < 1e-3, "{}", view(60.));
        assert!((view(140.) - fill(140.)).abs() < 1e-3);
        assert!((view(148.) - 150.).abs() < 1e-3, "no wider than the view");
    }

    #[test]
    fn a_small_map_fills_the_panel_wherever_the_player_stands() {
        let (_, _, min, span) = draw(&Level::Embassy.build(), |_| 256).unwrap();
        assert!(
            span.max_element() < VIEW,
            "Embassy is smaller than the view"
        );
        let side = BASE;
        let drawn = Drawn {
            key: None,
            min,
            span,
            side,
        };
        for feet in [min, min + span / 2., min + span] {
            let at = offset(&drawn, feet, side);
            let corner = chart_point(&drawn, min, side) + at;
            let far = chart_point(&drawn, min + span, side) + at;
            // The longer side runs edge to edge; the shorter one is centred.
            let long = if span.x >= span.y { 0 } else { 1 };
            assert!(corner[long].abs() < 1e-2, "{corner}");
            assert!((far[long] - side).abs() < 1e-2, "{far}");
            let short = 1 - long;
            assert!(
                (corner[short] - (side - far[short])).abs() < 1e-2,
                "centred"
            );
        }
    }

    #[test]
    fn world_points_land_on_the_same_feature_at_any_panel_size() {
        let map = Level::Embassy.build();
        let charts = [(176., 1.), (352., 2.)].map(|(side, scale)| {
            let (size, pixels, min, span) =
                draw(&map, |span| resolution(side, scale, span.max_element())).unwrap();
            let drawn = Drawn {
                key: None,
                min,
                span,
                side,
            };
            (side, size, pixels, drawn)
        });
        let (_, _, _, ref first) = charts[0];
        let corner = first.min + first.span;
        for (side, _, _, drawn) in &charts {
            let extent = drawn.span.max_element() * scale(*side, drawn.span.max_element());
            assert_eq!(chart_point(drawn, drawn.min, *side), Vec2::ZERO);
            assert!((chart_point(drawn, corner, *side).max_element() - extent).abs() < 1e-3);
            assert!((chart_point(drawn, corner + 99., *side).max_element() - extent).abs() < 1e-3);
        }
        let colour = |(side, size, pixels, drawn): &(f32, UVec2, Vec<u8>, Drawn), world: Vec2| {
            let extent = drawn.span.max_element() * scale(*side, drawn.span.max_element());
            let at = chart_point(drawn, world, *side) / extent * size.max_element() as f32;
            let texel = at.as_uvec2().min(*size - 1);
            let i = ((texel.y * size.x + texel.x) * 4) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
        };
        let mut matched = 0;
        for solid in &map.0 {
            if Shape::solid(solid.name, &solid.pose, solid.size).layer != Layer::Structure {
                continue;
            }
            let centre = solid.pose.translation.xz();
            let (a, b) = (colour(&charts[0], centre), colour(&charts[1], centre));
            if a != OUTLINE && b != OUTLINE {
                assert_eq!((a, b), (STRUCTURE, STRUCTURE), "{} at {centre}", solid.name);
                matched += 1;
            }
        }
        assert!(matched > 20, "compared {matched} structures");
    }
}
