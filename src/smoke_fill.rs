//! How a smoke grenade's cloud fills the space around it.
//!
//! Smokescreen floods the open space around the canister until it has used up
//! the cloud's volume, so smoke fills a room, runs through its doorways and
//! stops at its walls. Every side works the same cloud out from the same map.
//!
//! Shut doors and whole windows hold it back too. Those change during play, so
//! the server says which ones near a cloud have let it through ([`gaps`]),
//! and the smoke then flows on through them.

use super::{Range, Solid, maps::TerrainMesh, solid_index};
use avian3d::collision::collider::contact_query::intersection_test;
use avian3d::prelude::Collider;
use bevy::math::{Quat, UVec3, Vec3, Vec3Swizzles};
use smokescreen::{CloudSpec, Config, Style, Units};
use std::sync::{Arc, OnceLock};

/// Edge of a cell of smoke, metres.
const CELL: f32 = 0.3;
/// Cubic metres a cloud of the normal size fills, its thin outer veil
/// included.
const VOLUME: f32 = 335.;
/// How much harder smoke climbs than it spreads.
const UP_COST: f32 = 1.2;
/// How far from the canister smoke runs, in cells: across, and up.
const ACROSS: u32 = 72;
const UP: u32 = 28;

/// The space one cloud fills once it has poured out.
#[derive(Debug, PartialEq)]
pub struct Fill {
    /// The corner of the first cell, and the cells along each axis.
    pub min: Vec3,
    pub cells: UVec3,
    pub cell: f32,
    /// When the spreading smoke gets to each cell, from 0 to 1. 1 is never.
    reach: Vec<f32>,
    /// Cells inside a wall.
    solid: Vec<bool>,
    /// The box the smoke stays in.
    pub low: Vec3,
    pub high: Vec3,
}

/// The walls near a cloud, for Smokescreen to ask about.
#[derive(Default)]
struct Walls {
    /// Solids in reach with the corners of their boxes.
    near: Vec<(Solid, Vec3, Vec3)>,
    terrain: Option<TerrainMesh>,
    mesh: Option<Collider>,
}

impl Walls {
    fn around(map: &Range, pos: Vec3, size: f32, gaps: u64) -> Self {
        let (low, high) = reach(pos, size);
        let mut near = Vec::new();
        let grid = map.6.grid(&map.0);
        grid.near(low.xz(), high.xz(), &mut near);
        let near = near
            .iter()
            // What moves may stand differently for each player. Doors and
            // panes follow below, smoke passes the rest.
            .filter(|&&i| !map.6.moves(i, &map.0[i as usize]))
            .map(|&i| map.0[i as usize].clone())
            .filter(|s| !s.disabled)
            .chain(
                (barriers(map, pos, size).into_iter().enumerate())
                    .filter(|(i, _)| gaps & 1 << i == 0)
                    .map(|(_, (solid, _))| solid),
            )
            .filter_map(|s| {
                let half = solid_index::extent(&s);
                let (a, b) = (s.pose.translation - half, s.pose.translation + half);
                (a.cmple(high).all() && b.cmpge(low).all()).then_some((s, a, b))
            })
            .collect();
        Self {
            near,
            terrain: (map.5.terrain.as_ref()).and_then(|t| t.crop(low.xz(), high.xz())),
            mesh: map.5.collision_trimesh.clone(),
        }
    }
}

/// How far open a door lets smoke through.
const AJAR: f32 = 0.15;

/// The box around `pos` that a cloud of `size` stays in.
fn reach(pos: Vec3, size: f32) -> (Vec3, Vec3) {
    let half = UVec3::new(ACROSS, 2 * UP, ACROSS).as_vec3() * (0.5 * Fill::cell(size)) + 1.;
    (pos - half, pos + half)
}

/// The doors, shut, and windows, whole, in reach of a cloud at `pos`, the
/// nearest first, and whether each lets smoke through now.
fn barriers(map: &Range, pos: Vec3, size: f32) -> Vec<(Solid, bool)> {
    let (low, high) = reach(pos, size);
    let doors = (map.doors().iter()).map(|d| (d.solid, d.pose(0.), d.open > AJAR));
    let panes = (map.panes().iter()).map(|p| (p.solid, p.pose, p.state.broken()));
    let mut near: Vec<_> = (doors.chain(panes))
        .filter(|(_, pose, _)| {
            let at = pose.translation;
            at.cmpge(low).all() && at.cmple(high).all()
        })
        .map(|(solid, pose, gap)| {
            let solid = Solid {
                pose,
                ..map.0[solid].clone()
            };
            (solid, gap)
        })
        .collect();
    near.sort_by(|(a, _), (b, _)| {
        let far = |s: &Solid| s.pose.translation.distance_squared(pos);
        far(a).total_cmp(&far(b))
    });
    near.truncate(u64::BITS as usize);
    near
}

/// Which doors and windows near a cloud let smoke through now: a bit for
/// each, the nearest lowest.
pub fn gaps(map: &Range, pos: Vec3, size: f32) -> u64 {
    (barriers(map, pos, size).iter().enumerate())
        .filter(|(_, (_, gap))| *gap)
        .fold(0, |bits, (i, _)| bits | 1 << i)
}

impl smokescreen::Level for Walls {
    fn is_blocked(&self, center: Vec3, half: f32) -> bool {
        let half = half.max(0.001);
        let (low, high) = (center - half, center + half);
        if let Some(terrain) = &self.terrain
            && [(0., 0.), (-1., -1.), (-1., 1.), (1., -1.), (1., 1.)]
                .iter()
                .filter_map(|(x, z)| terrain.sample(center.x + x * half, center.z + z * half))
                .any(|(y, _)| y > low.y)
        {
            return true;
        }
        let cube = Collider::cuboid(2. * half, 2. * half, 2. * half);
        let meets = |other: &Collider, at: Vec3, turn: Quat| {
            intersection_test(&cube, center, Quat::IDENTITY, other, at, turn).unwrap_or(true)
        };
        self.near.iter().any(|(s, a, b)| {
            a.cmplt(high).all()
                && b.cmpgt(low).all()
                && meets(&s.collider, s.pose.translation, s.pose.rotation)
        }) || self
            .mesh
            .as_ref()
            .is_some_and(|mesh| meets(mesh, Vec3::ZERO, Quat::IDENTITY))
    }

    /// Only Smokescreen's own renderer asks this.
    fn ray_hit(&self, _: Vec3, _: Vec3, _: f32) -> bool {
        false
    }
}

impl Fill {
    /// Floods the space around a canister at `pos` with a cloud of `size`
    /// metres in radius in the open.
    pub fn new(map: &Range, pos: Vec3, size: f32) -> Self {
        let walls = Walls::around(map, pos, size, gaps(map, pos, size));
        Self::flood(&walls, pos, size)
    }

    fn cell(size: f32) -> f32 {
        // A wider cloud has wider cells, so it costs as much.
        CELL * (size / super::SMOKE_RADIUS).max(1.)
    }

    fn flood(walls: &Walls, pos: Vec3, size: f32) -> Self {
        let scale = size / super::SMOKE_RADIUS;
        let cell = Self::cell(size);
        let mut config = Config::new(Units::METRES_Y_UP, 64.);
        config.tuning.voxel_size = cell;
        config.tuning.grid_dims = UVec3::new(ACROSS, UP, ACROSS);
        config.tuning.volume = VOLUME * scale.powi(3);
        config.tuning.up_cost = UP_COST;
        let spec = CloudSpec::new(pos, 0, CloudSpec::seed_from_origin(pos), Style::Volumetric);
        let shape = smokescreen::fill_cloud(&config, &spec, walls);
        let grid = &shape.grid;
        Self {
            min: grid.min,
            cells: grid.dims,
            cell: grid.voxel_size,
            reach: grid.distance.iter().map(|&d| f32::from(d) / 255.).collect(),
            solid: (grid.occupancy.iter())
                .map(|&o| o == smokescreen::grid::occupancy::SOLID)
                .collect(),
            low: grid.bounds_min,
            high: grid.bounds_max,
        }
    }

    /// Cubic metres of open space the smoke fills.
    pub fn volume(&self) -> f32 {
        self.reach.iter().filter(|&&r| r < 1.).count() as f32 * self.cell.powi(3)
    }

    /// The density at `at`, from 0 to 1. Walls don't thin the smoke in front
    /// of them.
    pub fn density(&self, at: Vec3, front: f32) -> f32 {
        if at.cmplt(self.low).any() || at.cmpgt(self.high).any() {
            return 0.;
        }
        let last = self.cells - 1;
        let p = ((at - self.min) / self.cell - 0.5).clamp(Vec3::ZERO, last.as_vec3());
        let low = p.as_uvec3();
        let share = p - low.as_vec3();
        let (mut sum, mut open) = (0., 0.);
        for corner in 0..8u32 {
            let step = UVec3::new(corner & 1, corner >> 1 & 1, corner >> 2);
            let c = (low + step).min(last);
            let i = (c.x + self.cells.x * (c.y + self.cells.y * c.z)) as usize;
            if self.solid.get(i) == Some(&true) {
                continue;
            }
            let weight: f32 = (0..3)
                .map(|k| {
                    if step[k] == 1 {
                        share[k]
                    } else {
                        1. - share[k]
                    }
                })
                .product();
            open += weight;
            if weight > 0. {
                sum += weight * thickness(self.reach[i], front);
            }
        }
        if open > 1e-4 { sum / open } else { 0. }
    }
}

/// The stretch of the way from `from` to `to` inside the box from `low` to
/// `high`, as shares of it.
pub fn crossing(from: Vec3, to: Vec3, low: Vec3, high: Vec3) -> Option<(f32, f32)> {
    let inverse = (to - from).recip();
    let (a, b) = ((low - from) * inverse, (high - from) * inverse);
    // A line along a face gives NaN, which `min` and `max` skip.
    let enter = a.min(b).to_array().into_iter().fold(0., f32::max);
    let leave = a.max(b).to_array().into_iter().fold(1., f32::min);
    (enter < leave).then_some((enter, leave))
}

/// A cloud as it hangs at one moment: its space, and the one it had before a
/// door opened or a window broke, which it is leaving.
pub struct Cloud<'a> {
    pub fill: &'a Fill,
    /// How far it has spread through its space.
    pub front: f32,
    pub(super) before: Option<(&'a Fill, f32, f32)>,
}

impl Cloud<'_> {
    /// Whether it is flowing on through a new gap.
    pub fn moving(&self) -> bool {
        self.before.is_some()
    }
    /// The box it stays in.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let (low, high) = (self.fill.low, self.fill.high);
        self.before.map_or((low, high), |(old, ..)| {
            (low.min(old.low), high.max(old.high))
        })
    }
    /// The density at `at`, from 0 to 1.
    pub fn density(&self, at: Vec3) -> f32 {
        let now = self.fill.density(at, self.front);
        self.before.map_or(now, |(old, front, left)| {
            now.max(left * old.density(at, front))
        })
    }
}

/// A cloud's space, worked out once in the background and shared by every
/// copy of the cloud.
pub struct Filling {
    walls: Walls,
    pub pos: Vec3,
    pub size: f32,
    /// The doors and windows that let smoke through, see [`gaps`].
    pub gaps: u64,
    fill: OnceLock<Fill>,
}

impl Filling {
    /// Starts on the space around a canister at `pos`.
    pub fn start(map: &Range, pos: Vec3, size: f32, gaps: u64) -> Arc<Self> {
        let filling = Arc::new(Self {
            walls: Walls::around(map, pos, size, gaps),
            pos,
            size,
            gaps,
            fill: OnceLock::new(),
        });
        let worker = filling.clone();
        // Without a thread, whoever needs it first works it out.
        let _ = std::thread::Builder::new()
            .name("smoke".into())
            .spawn(move || {
                worker.wait();
            });
        filling
    }
    /// The space, if it is known by now.
    pub fn ready(&self) -> Option<&Fill> {
        self.fill.get()
    }
    /// The space, waiting for it if need be.
    pub fn wait(&self) -> &Fill {
        self.fill
            .get_or_init(|| Fill::flood(&self.walls, self.pos, self.size))
    }
}

/// The same canister on the same map fills the same space.
impl PartialEq for Filling {
    fn eq(&self, other: &Self) -> bool {
        (self.pos, self.size, self.gaps) == (other.pos, other.size, other.gaps)
    }
}

impl std::fmt::Debug for Filling {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Filling")
            .field("pos", &self.pos)
            .field("size", &self.size)
            .field("gaps", &self.gaps)
            .finish_non_exhaustive()
    }
}

/// How thick smoke is where it arrives at `reach`, with a soft edge.
fn thickness(reach: f32, front: f32) -> f32 {
    let ease = |from: f32, to: f32| {
        let t = ((reach - from) / (to - from)).clamp(0., 1.);
        1. - t * t * (3. - 2. * t)
    };
    // Smokescreen marks filled cells 0 to 0.8, so the veil fades out just
    // where they end.
    ease(0.6, 0.86) * ease(front - 0.25, front)
}

#[cfg(test)]
mod tests {
    use super::super::Smoke;
    use super::*;
    use bevy::math::vec3;

    /// Two rooms 6 m wide and 3 m high, side by side with a wall between
    /// them, and a doorway out of the left one.
    fn rooms() -> Range {
        let mut map = Range::default();
        map.block("ground", vec3(0., -0.5, 0.), vec3(80., 1., 80.), 0);
        map.block("roof", vec3(0., 3.1, 0.), vec3(12.4, 0.2, 6.4), 0);
        for x in [-6.1, 0., 6.1] {
            map.block("wall", vec3(x, 1.5, 0.), vec3(0.1, 3., 6.4), 0);
        }
        map.block("wall", vec3(0., 1.5, -3.1), vec3(12.4, 3., 0.2), 0);
        map.block("wall", vec3(3., 1.5, 3.1), vec3(6.2, 3., 0.2), 0);
        map.block("wall", vec3(-5., 1.5, 3.1), vec3(2.2, 3., 0.2), 0);
        map.block("wall", vec3(-1.2, 1.5, 3.1), vec3(2.2, 3., 0.2), 0);
        map
    }

    fn cloud(map: &Range, at: Vec3) -> Smoke {
        let mut cloud = Smoke::new(at);
        cloud.settle(map);
        cloud.age = 8.;
        cloud
    }

    #[test]
    fn smoke_fills_a_room_leaves_by_the_doorway_and_stops_at_the_walls() {
        let map = rooms();
        let cloud = cloud(&map, vec3(-3., 0.05, 0.));
        let fill = cloud.fill_now();
        let at = |x, y, z| fill.density(vec3(x, y, z), cloud.front());
        for corner in [(-5.8, -2.8), (-0.3, -2.8), (-5.8, 2.7), (-0.3, 2.7)] {
            for y in [0.2, 1.5, 2.8] {
                let thick = at(corner.0, y, corner.1);
                assert!(thick > 0.5, "{corner:?} {y}: {thick}");
            }
        }
        for x in [0.5, 1., 3., 5.5] {
            for z in [-2.8, 0., 2.8] {
                assert_eq!(at(x, 1.5, z), 0., "through the wall to {x} {z}");
            }
        }
        assert!(at(-3., 1.2, 4.5) > 0.3, "out of the doorway");
        // Someone in the other room sees across it, nobody across the first.
        assert!(!cloud.blocks(vec3(0.4, 1.6, -2.5), vec3(5.5, 1.6, 2.5)));
        assert!(cloud.blocks(vec3(-5.5, 1.6, -2.5), vec3(-0.5, 1.6, 2.5)));
    }

    #[test]
    fn smoke_in_the_open_has_the_size_asked_for() {
        let mut map = Range::default();
        map.block("ground", vec3(0., -0.5, 0.), vec3(80., 1., 80.), 0);
        let cloud = cloud(&map, Vec3::ZERO);
        // How far to the side of the canister, and above it, it still hides
        // what is behind it. 4.7 and 4.4 m are a tenth and a seventh more
        // than before it knew of walls.
        let hides = |by: Vec3| cloud.blocks(by + vec3(0., 0., 15.), by - vec3(0., 0., 15.));
        let reach = |axis: Vec3, from: Vec3| {
            (0..100)
                .map(|i| i as f32 * 0.1)
                .take_while(|&d| hides(from + axis * d))
                .last()
                .unwrap_or(0.)
        };
        let side = [Vec3::X, Vec3::NEG_X].map(|axis| reach(axis, Vec3::Y * 1.3));
        let up = reach(Vec3::Y, Vec3::Y * 0.3) + 0.3;
        println!("side {side:?} up {up} volume {}", cloud.fill_now().volume());
        assert!(side.iter().all(|d| (4.5..=5.).contains(d)), "{side:?}");
        assert!((4.2..=4.6).contains(&up), "{up}");
    }

    /// Hangs a door in the doorway of [`rooms`].
    fn hang_door(map: &mut Range) {
        let door = serde_json::json!({
            "hinge": [-3.9, 0., 3.1], "yaw": 0., "size": [1.6, 3., 0.05],
            "swing": 1.6, "color": 0
        });
        map.add_door(&serde_json::from_value(door).unwrap());
    }

    #[test]
    fn a_shut_door_holds_smoke_until_it_opens() {
        let mut map = rooms();
        hang_door(&mut map);
        let mut smoke = cloud(&map, vec3(-3., 0.05, 0.));
        smoke.fill_now();
        let outside = vec3(-3., 1.2, 4.5);
        let there = |s: &Smoke, at| s.cloud().unwrap().density(at);
        assert_eq!(there(&smoke, outside), 0., "the door is shut");
        // Ajar by a crack it still holds.
        map.set_door_states(&[20]);
        smoke.settle(&map);
        smoke.fill_now();
        assert!(!smoke.cloud().unwrap().moving());
        // Opened, the smoke flows out over a few seconds, and the room stays
        // full meanwhile.
        map.set_door_states(&[255]);
        smoke.settle(&map);
        smoke.fill_now();
        assert_eq!(there(&smoke, outside), 0., "not at once");
        let mut out = vec![];
        for _ in 0..32 {
            assert!(!smoke.step(0.1));
            out.push(there(&smoke, outside));
            let (eye, feet) = (vec3(-5.5, 1.6, -2.5), vec3(-0.5, 1.6, 2.5));
            assert!(smoke.blocks(eye, feet), "{}", out.len());
        }
        assert!(out[1] < 0.1 && out[31] > 0.3, "{out:?}");
        // Shutting it again does not take back what got out.
        map.set_door_states(&[0]);
        smoke.settle(&map);
        smoke.fill_now();
        assert!(there(&smoke, outside) > 0.3);
    }

    #[test]
    fn a_whole_window_holds_smoke_until_it_breaks() {
        let mut map = rooms();
        let pane = serde_json::json!({
            "pos": [-3.1, 1.5, 3.1], "rot": [0., 0., 0., 1.],
            "size": [1.6, 3., 0.02], "color": 0, "health": 1, "retention": 0.9
        });
        map.add_window(&serde_json::from_value(pane).unwrap());
        let at = vec3(-3., 0.05, 0.);
        let outside = vec3(-3., 1.2, 4.5);
        assert_eq!(Fill::new(&map, at, 5.).density(outside, 1.25), 0.);
        assert!(map.strike_pane(0, Vec3::Z));
        assert!(Fill::new(&map, at, 5.).density(outside, 1.25) > 0.3);
    }

    #[test]
    fn every_side_fills_the_space_the_server_says_is_open() {
        // The door stands differently for each player, a moment long.
        let (mut mine, mut theirs) = (rooms(), rooms());
        hang_door(&mut mine);
        hang_door(&mut theirs);
        mine.set_door_states(&[255]);
        let at = vec3(-3., 0.05, 0.);
        for gaps in [0, 1] {
            let [a, b] = [&mine, &theirs].map(|map| Filling::start(map, at, 5., gaps));
            assert_eq!(a.wait(), b.wait());
        }
        assert_eq!((gaps(&mine, at, 5.), gaps(&theirs, at, 5.)), (1, 0));
    }

    #[test]
    fn every_door_and_window_near_a_cloud_has_a_bit() {
        for level in [super::super::Level::Embassy, super::super::Level::Castle] {
            let map = level.build();
            let solids =
                (map.doors().iter().map(|d| d.solid)).chain(map.panes().iter().map(|p| p.solid));
            let most = solids
                .map(|i| barriers(&map, map.0[i].pose.translation, 5.).len())
                .max();
            assert!(most < Some(64), "{level:?}: {most:?}");
        }
    }

    #[test]
    fn smoke_lies_on_terrain_and_stops_at_it() {
        let mut map = Range::default();
        // A slope of one in two, from 0 up to 30 m.
        map.5.terrain = Some(TerrainMesh {
            heights: (0..61 * 61).map(|i| (i % 61) as f32 * 0.5).collect(),
            ..flat_terrain()
        });
        let ground = |x: f32| (x + 30.) * 0.5;
        let fill = Fill::new(&map, vec3(0., ground(0.) + 0.05, 0.), 5.);
        let at = |x: f32, up: f32| fill.density(vec3(x, ground(x) + up, 0.), 1.25);
        for x in [-2.5, 0., 2.] {
            assert!(at(x, 0.3) > 0.5, "{x}: {}", at(x, 0.3));
            assert_eq!(at(x, -1.), 0., "underground at {x}");
        }
    }

    fn flat_terrain() -> TerrainMesh {
        serde_json::from_value(serde_json::json!({
            "origin": [-30., -30.], "cell_size": 1., "cols": 61, "rows": 61,
            "heights": []
        }))
        .unwrap()
    }
}
