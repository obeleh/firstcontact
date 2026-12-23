//! Bottom-left minimap (#104): the loaded map's ground outline, its
//! structures and trees, with the local player's position and heading.
//! North-up: world -Z points up the panel and +X to the right.
//!
//! Enemies show as red blips (#105-#108): an exact dot where you or a
//! teammate last saw them, and a fainter, offset blip where they were
//! heard walking, sprinting or firing nearby.

use super::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::collections::HashMap;

/// Longest panel side in logical pixels.
const SIZE: f32 = 176.;
/// Longest texture side in texels.
const RES: u32 = 256;

const OUTLINE: [u8; 4] = [124, 196, 160, 255];
const GROUND: [u8; 4] = [44, 60, 52, 255];
const LOW: [u8; 4] = [86, 106, 96, 255];
const TREE: [u8; 4] = [70, 124, 82, 255];
const STRUCTURE: [u8; 4] = [196, 220, 206, 255];

/// A spotted enemy stays marked where they were last seen for `HOLD`
/// seconds after sight breaks, then fades out over `FADE`.
const HOLD: f32 = 5.;
const FADE: f32 = 3.;
/// A heard enemy's blip fades out over this many seconds.
const ECHO: f32 = 2.;
const WALK: (f32, f32) = (0.5, 10.);
const SPRINT: (f32, f32) = (5., 20.);
const SHOT_RANGE: f32 = 50.;
/// Heard blips sit up to this share of the hearing range off the enemy.
const VAGUE: f32 = 0.25;
const SCAN: f32 = 0.1;
const BLIPS: usize = 16;

#[derive(Component)]
pub(super) struct Minimap;
#[derive(Component)]
pub(super) struct Chart;
#[derive(Component)]
pub(super) struct You;
#[derive(Component)]
pub(super) struct Blip(usize);

/// World rectangle the texture covers, keyed by the map it was drawn from.
#[derive(Resource, Default)]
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
                    for slot in 0..BLIPS {
                        chart.spawn((
                            Blip(slot),
                            Node {
                                position_type: PositionType::Absolute,
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                            BackgroundColor(Color::NONE),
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
    mut drawn: ResMut<Drawn>,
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

#[derive(Default)]
struct Track {
    seen: Option<(f32, Vec2)>,
    heard: Option<(f32, Vec2)>,
    shots: Option<u32>,
}

/// What you and your team know about each enemy.
#[derive(Resource, Default)]
pub(super) struct Contacts {
    tracks: HashMap<u64, Track>,
    scanned: f32,
}

struct Enemy {
    id: u64,
    feet: Vec3,
    speed: f32,
    alive: bool,
    shots: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Mark {
    at: Vec2,
    alpha: f32,
    exact: bool,
}

/// A stable offset for a heard enemy that changes every two seconds, so
/// the blip shows roughly where they are without tracking them exactly.
fn vague(id: u64, now: f32, range: f32) -> Vec2 {
    let mut h = id ^ ((now / 2.) as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    h = (h ^ (h >> 31)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 29;
    let angle = (h & 0xffff) as f32 / 65536. * std::f32::consts::TAU;
    let reach = ((h >> 16) & 0xffff) as f32 / 65536.;
    Vec2::from_angle(angle) * reach * range * VAGUE
}

impl Contacts {
    /// Update every track from one look at the enemies. `listeners` are
    /// the feet of you and your living teammates.
    fn observe(
        &mut self,
        now: f32,
        listeners: &[Vec3],
        enemies: &[Enemy],
        mut sees: impl FnMut(&Enemy) -> bool,
    ) {
        self.tracks
            .retain(|id, _| enemies.iter().any(|e| e.id == *id));
        for enemy in enemies {
            let track = self.tracks.entry(enemy.id).or_default();
            let fired = enemy
                .shots
                .is_some_and(|n| track.shots.is_some_and(|m| m != n));
            if enemy.shots.is_some() {
                track.shots = enemy.shots;
            }
            if !enemy.alive {
                (track.seen, track.heard) = (None, None);
                continue;
            }
            if sees(enemy) {
                track.seen = Some((now, enemy.feet.xz()));
            }
            let range = if fired {
                SHOT_RANGE
            } else if enemy.speed > SPRINT.0 {
                SPRINT.1
            } else if enemy.speed > WALK.0 {
                WALK.1
            } else {
                0.
            };
            let near = listeners
                .iter()
                .any(|l| l.xz().distance(enemy.feet.xz()) <= range);
            if near {
                let at = enemy.feet.xz() + vague(enemy.id, now, range);
                track.heard = Some((now, at));
            }
        }
    }

    fn marks(&self, now: f32) -> Vec<Mark> {
        let mut marks: Vec<Mark> = self
            .tracks
            .values()
            .filter_map(|track| {
                if let Some((at, spot)) = track.seen.filter(|(at, _)| now - at < HOLD + FADE) {
                    let alpha = 1. - ((now - at - HOLD) / FADE).clamp(0., 1.);
                    return Some(Mark {
                        at: spot,
                        alpha,
                        exact: true,
                    });
                }
                let (at, spot) = track.heard.filter(|(at, _)| now - at < ECHO)?;
                Some(Mark {
                    at: spot,
                    alpha: 0.6 * (1. - (now - at) / ECHO),
                    exact: false,
                })
            })
            .collect();
        marks.sort_by(|a, b| b.alpha.total_cmp(&a.alpha));
        marks.truncate(BLIPS);
        marks
    }
}

/// Whether anyone at `eyes` has a clear sightline to the enemy's torso.
fn spotted(map: &Range, eyes: &[Vec3], enemy: &Enemy, height: f32) -> bool {
    let targets = [0.55, 0.9].map(|share| enemy.feet + Vec3::Y * height * share);
    eyes.iter().any(|&eye| {
        targets.iter().any(|&to| {
            let (dir, dist) = (to - eye).normalize_and_length();
            dist < 1e-3
                || (map.ray(eye, dir, dist * 0.995).is_none()
                    && !map.sight_blocked_by_camo_net(eye, to))
        })
    })
}

pub(super) fn contacts(
    map: Res<Range>,
    player: Res<Player>,
    link: Option<Res<net::Client>>,
    flashes: Res<muzzle_flash::MuzzleFlashes>,
    time: Res<Time>,
    drawn: Res<Drawn>,
    mut contacts: ResMut<Contacts>,
    mut blips: Query<(&Blip, &mut Node, &mut BackgroundColor, &mut Visibility)>,
) {
    let now = time.elapsed_secs();
    if let Some(link) = link.as_deref()
        && now - contacts.scanned >= SCAN
    {
        contacts.scanned = now;
        let mine = link.team(link.id);
        let friend = |id| mine.is_some() && link.team(id) == mine;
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
                if pose.alive {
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
                alive: pose.alive,
                shots: flashes.remotes.get(&pose.id).map(|f| f.shots()),
            });
        }
        contacts.observe(now, &listeners, &enemies, |e| {
            spotted(&map, &eyes, e, heights[&e.id])
        });
    } else if link.is_none() {
        contacts.tracks.clear();
    }
    let marks = if drawn.span == Vec2::ZERO {
        vec![]
    } else {
        contacts.marks(now)
    };
    for (blip, mut node, mut color, mut visible) in &mut blips {
        let Some(mark) = marks.get(blip.0) else {
            visible.set_if_neq(Visibility::Hidden);
            continue;
        };
        let at = ((mark.at - drawn.min) / drawn.span).clamp(Vec2::ZERO, Vec2::ONE);
        let size = if mark.exact { 6. } else { 12. };
        node.left = percent(at.x * 100.);
        node.top = percent(at.y * 100.);
        node.width = px(size);
        node.height = px(size);
        node.margin = UiRect {
            left: px(-size / 2.),
            top: px(-size / 2.),
            ..default()
        };
        color.0 = scene::color(hud_style::ALERT_RED).with_alpha(mark.alpha);
        visible.set_if_neq(Visibility::Inherited);
    }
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
    fn a_teammate_hears_for_the_team_and_heard_blips_fade() {
        let mut intel = Contacts::default();
        let feet = vec3(100., 0., 0.);
        let team = [Vec3::ZERO, vec3(95., 0., 0.)];
        intel.observe(0., &team, &[enemy(feet, 3., 0)], |_| false);
        assert!((intel.marks(1.)[0].alpha - 0.3).abs() < 1e-5);
        assert!(intel.marks(2.).is_empty());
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
        };
        let (at, turn) = place(&drawn, vec3(0., 0., 10.), 0.);
        assert_eq!(at, vec2(0.5, 0.5));
        assert_eq!(turn, 0.);
        let (edge, _) = place(&drawn, vec3(99., 0., -99.), 0.);
        assert_eq!(edge, vec2(1., 0.));
    }
}
