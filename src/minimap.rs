//! Bottom-left minimap (#104): the loaded map's ground outline, its
//! structures and trees, with the local player's position and heading.
//! North-up: world -Z points up the panel and +X to the right.

use super::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// Longest panel side in logical pixels.
const SIZE: f32 = 176.;
/// Longest texture side in texels.
const RES: u32 = 256;

const OUTLINE: [u8; 4] = [124, 196, 160, 255];
const GROUND: [u8; 4] = [44, 60, 52, 255];
const LOW: [u8; 4] = [86, 106, 96, 255];
const TREE: [u8; 4] = [70, 124, 82, 255];
const STRUCTURE: [u8; 4] = [196, 220, 206, 255];

#[derive(Component)]
pub(super) struct Minimap;
#[derive(Component)]
pub(super) struct Chart;
#[derive(Component)]
pub(super) struct You;

/// World rectangle the texture covers, keyed by the map it was drawn from.
#[derive(Default)]
pub(super) struct Drawn {
    key: Option<(Level, Option<[u8; 32]>, usize)>,
    min: Vec2,
    span: Vec2,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Layer {
    Ground,
    Low,
    Tree,
    Structure,
}

/// Footprints above this many square metres are terrain masses (hills,
/// cliffs) rather than buildings, so they draw in the low tone.
const TERRAIN_AREA: f32 = 1_500.;

fn layer(name: &str, bottom: f32, height: f32, area: f32) -> Layer {
    match name {
        "ground" | "asphalt" => Layer::Ground,
        "trunk" => Layer::Tree,
        _ if area > TERRAIN_AREA => Layer::Low,
        _ if height >= 1.5 || bottom + height >= 2. => Layer::Structure,
        _ if height < 0.3 && bottom < 0.5 => Layer::Ground,
        _ => Layer::Low,
    }
}

/// Footprint of a solid on the ground plane: the convex hull of its
/// corners projected onto `(x, z)`, plus its vertical bounds.
fn footprint(solid: &Solid) -> (Vec<Vec2>, f32, f32) {
    let half = solid.size * 0.5;
    let mut corners = Vec::with_capacity(8);
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    for i in 0..8 {
        let local = vec3(
            if i & 1 == 0 { -half.x } else { half.x },
            if i & 2 == 0 { -half.y } else { half.y },
            if i & 4 == 0 { -half.z } else { half.z },
        );
        let p = solid.pose.transform_point(local);
        low = low.min(p.y);
        high = high.max(p.y);
        corners.push(p.xz());
    }
    (hull(corners), low, high - low)
}

fn hull(mut points: Vec<Vec2>) -> Vec<Vec2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let cross = |o: Vec2, a: Vec2, b: Vec2| (a - o).perp_dot(b - o);
    let mut out: Vec<Vec2> = Vec::with_capacity(points.len() * 2);
    for pass in [
        &points[..],
        &points.iter().rev().copied().collect::<Vec<_>>()[..],
    ] {
        let start = out.len();
        for &p in pass {
            while out.len() >= start + 2 && cross(out[out.len() - 2], out[out.len() - 1], p) <= 0. {
                out.pop();
            }
            out.push(p);
        }
        out.pop();
    }
    out
}

fn area(polygon: &[Vec2]) -> f32 {
    let edges = polygon.iter().zip(polygon.iter().cycle().skip(1));
    edges.map(|(a, b)| a.perp_dot(*b)).sum::<f32>().abs() * 0.5
}

/// Whether `p` lies inside the counter-clockwise polygon or within `grow`
/// of its edge, so walls thinner than a texel still show up.
fn covers(polygon: &[Vec2], p: Vec2, grow: f32) -> bool {
    let mut edges = polygon.iter().zip(polygon.iter().cycle().skip(1));
    let inside = polygon.len() >= 3 && edges.clone().all(|(&a, &b)| (b - a).perp_dot(p - a) >= 0.);
    inside
        || edges.any(|(&a, &b)| {
            let along = b - a;
            let t = ((p - a).dot(along) / along.length_squared().max(1e-6)).clamp(0., 1.);
            p.distance(a + along * t) <= grow
        })
}

struct Shape {
    layer: Layer,
    polygon: Vec<Vec2>,
}

fn shapes(map: &Range) -> Vec<Shape> {
    let mut out: Vec<Shape> = map
        .0
        .iter()
        .map(|solid| {
            let (polygon, bottom, height) = footprint(solid);
            Shape {
                layer: layer(solid.name, bottom, height, area(&polygon)),
                polygon,
            }
        })
        .collect();
    for (name, pose) in &map.1 {
        if foliage_concealment_height(name) < 4. {
            continue;
        }
        let radius = 1.6 * pose.scale.x.abs().max(pose.scale.z.abs());
        let polygon = (0..8)
            .map(|i| {
                let angle = i as f32 * std::f32::consts::TAU / 8.;
                pose.translation.xz() + Vec2::from_angle(angle) * radius
            })
            .collect();
        out.push(Shape {
            layer: Layer::Tree,
            polygon,
        });
    }
    out
}

fn bounds(shapes: &[Shape]) -> Option<(Vec2, Vec2)> {
    let ground = shapes.iter().any(|s| s.layer == Layer::Ground);
    let points = shapes
        .iter()
        .filter(|s| !ground || s.layer == Layer::Ground)
        .flat_map(|s| s.polygon.iter().copied());
    let (min, max) = points.fold((Vec2::MAX, Vec2::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
    (min.x < max.x && min.y < max.y).then_some((min, max))
}

/// Rasterise the map into RGBA texels. Returns the texture size and the
/// world rectangle it covers.
fn draw(map: &Range) -> Option<(UVec2, Vec<u8>, Vec2, Vec2)> {
    let shapes = shapes(map);
    let (min, max) = bounds(&shapes)?;
    let pad = (max - min).max_element() * 0.02;
    let (min, span) = (min - pad, max - min + 2. * pad);
    let texel = span.max_element() / RES as f32;
    let size = (span / texel).ceil().as_uvec2().max(UVec2::ONE);
    let mut layers = vec![None; (size.x * size.y) as usize];
    for kind in [Layer::Ground, Layer::Low, Layer::Tree, Layer::Structure] {
        let grow = if kind == Layer::Tree {
            texel
        } else {
            texel * 0.5
        };
        for shape in shapes.iter().filter(|s| s.layer == kind) {
            let (lo, hi) = shape
                .polygon
                .iter()
                .fold((Vec2::MAX, Vec2::MIN), |(lo, hi), &p| {
                    (lo.min(p), hi.max(p))
                });
            let first = ((lo - grow - min) / texel)
                .floor()
                .max(Vec2::ZERO)
                .as_uvec2();
            let last = ((hi + grow - min) / texel).ceil().as_uvec2().min(size);
            for y in first.y..last.y {
                for x in first.x..last.x {
                    let p = min + (vec2(x as f32, y as f32) + 0.5) * texel;
                    if covers(&shape.polygon, p, grow) {
                        layers[(y * size.x + x) as usize] = Some(kind);
                    }
                }
            }
        }
    }
    let at = |x: i64, y: i64| {
        (x >= 0 && y >= 0 && x < size.x as i64 && y < size.y as i64)
            .then(|| layers[(y as u32 * size.x + x as u32) as usize])
            .flatten()
    };
    let mut pixels = vec![0; layers.len() * 4];
    for (i, texel) in pixels.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as u32 % size.x) as i64, (i as u32 / size.x) as i64);
        let Some(kind) = layers[i] else { continue };
        let edge = [(-1, 0), (1, 0), (0, -1), (0, 1)]
            .iter()
            .any(|(dx, dy)| at(x + dx, y + dy).is_none());
        texel.copy_from_slice(&match kind {
            _ if edge => OUTLINE,
            Layer::Ground => GROUND,
            Layer::Low => LOW,
            Layer::Tree => TREE,
            Layer::Structure => STRUCTURE,
        });
    }
    Some((size, pixels, min, span))
}

pub(super) fn spawn(column: &mut ChildSpawnerCommands, images: &mut Assets<Image>) {
    let image = images.add(Image::default());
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
                    Chart,
                    ImageNode::new(image),
                    Node {
                        width: px(SIZE),
                        height: px(SIZE),
                        ..default()
                    },
                ))
                .with_children(|chart| {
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
                            marker.spawn((
                                Node {
                                    position_type: PositionType::Absolute,
                                    left: px(7),
                                    top: px(0),
                                    width: px(2),
                                    height: px(8),
                                    ..default()
                                },
                                BackgroundColor(scene::color(hud_style::WARN_AMBER)),
                            ));
                            marker.spawn((
                                Node {
                                    width: px(6),
                                    height: px(6),
                                    border_radius: BorderRadius::MAX,
                                    ..default()
                                },
                                BackgroundColor(scene::color(hud_style::WARN_AMBER)),
                            ));
                        });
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

pub(super) fn update(
    map: Res<Range>,
    player: Res<Player>,
    mut drawn: Local<Drawn>,
    mut images: ResMut<Assets<Image>>,
    mut panel: Single<&mut Visibility, With<Minimap>>,
    chart: Single<(&ImageNode, &mut Node), (With<Chart>, Without<You>)>,
    you: Single<(&mut Node, &mut UiTransform), With<You>>,
) {
    let key = Some((map.3, map.4, map.0.len()));
    if drawn.key != key {
        drawn.key = key;
        let (image, mut node) = chart.into_inner();
        let Some((size, pixels, min, span)) = draw(&map) else {
            drawn.span = Vec2::ZERO;
            panel.set_if_neq(Visibility::Hidden);
            return;
        };
        (drawn.min, drawn.span) = (min, span);
        if let Some(target) = images.get_mut(&image.image) {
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
        let scale = SIZE / size.max_element() as f32;
        node.width = px(size.x as f32 * scale);
        node.height = px(size.y as f32 * scale);
        panel.set_if_neq(Visibility::Inherited);
    }
    if drawn.span == Vec2::ZERO {
        return;
    }
    let (at, turn) = place(&drawn, player.feet, player.yaw);
    let (mut node, mut transform) = you.into_inner();
    node.left = percent(at.x * 100.);
    node.top = percent(at.y * 100.);
    transform.rotation = Rot2::radians(turn);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_follow_name_and_height() {
        assert_eq!(layer("ground", -1., 1., 9e4), Layer::Ground);
        assert_eq!(layer("trunk", 0., 6., 0.1), Layer::Tree);
        assert_eq!(layer("brick", 0., 3., 40.), Layer::Structure);
        assert_eq!(layer("roof", 5.2, 0.3, 700.), Layer::Structure);
        assert_eq!(layer("wall", 8., 29., 1e4), Layer::Low, "hillside block");
        assert_eq!(layer("step", 0., 0.4, 2.), Layer::Low);
        assert_eq!(layer("stone", 0., 0.01, 30.), Layer::Ground);
    }

    #[test]
    fn rotated_box_projects_to_its_turned_footprint() {
        let solid = |rot| Solid {
            name: "wall",
            pose: Transform::from_rotation(rot),
            size: vec3(4., 2., 0.2),
            color: 0,
            collision_only: false,
            collider: avian3d::prelude::Collider::cuboid(4., 2., 0.2),
        };
        let (flat, _, height) = footprint(&solid(Quat::IDENTITY));
        assert!(covers(&flat, vec2(1.9, 0.), 0.));
        assert!(!covers(&flat, vec2(0., 1.), 0.));
        assert!((height - 2.).abs() < 1e-5);
        assert!((area(&flat) - 0.8).abs() < 1e-4);
        let (turned, _, _) = footprint(&solid(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)));
        assert!(covers(&turned, vec2(0., 1.9), 0.));
        assert!(!covers(&turned, vec2(1.9, 0.), 0.));
        assert!(
            covers(&turned, vec2(0.3, 0.), 0.25),
            "thin walls grow to a texel"
        );
    }

    #[test]
    fn every_shipped_map_draws_an_outlined_chart() {
        for level in [Level::Range, Level::Embassy, Level::Castle] {
            let (size, pixels, _, span) = draw(&level.build()).expect("map draws");
            assert_eq!(size.max_element(), RES, "{level:?}");
            assert!(span.min_element() > 20., "{level:?}");
            let count = |rgba: [u8; 4]| pixels.chunks_exact(4).filter(|p| *p == rgba).count();
            assert!(count(OUTLINE) > 0 && count(GROUND) > 0, "{level:?}");
            assert!(count(STRUCTURE) > 50, "{level:?} shows its structures");
        }
    }

    #[test]
    fn heading_points_up_the_chart_when_facing_north() {
        let drawn = Drawn {
            key: None,
            min: vec2(-10., -10.),
            span: vec2(20., 40.),
        };
        let (at, turn) = place(&drawn, vec3(0., 0., 10.), 0.);
        assert_eq!(at, vec2(0.5, 0.5));
        assert_eq!(turn, 0.);
        let (edge, _) = place(&drawn, vec3(99., 0., -99.), 0.);
        assert_eq!(edge, vec2(1., 0.));
    }
}
