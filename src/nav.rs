//! Walkable navigation for bots (#177).
//!
//! A bot routes over a grid of [`CELL`]-sized cells laid on the map's
//! collision geometry: boxes, terrain and converted trimeshes alike. A cell is
//! a floor a standing soldier fits on. Two neighbouring cells connect when a
//! soldier can walk from one to the other the way `Player::walk` moves: up
//! steps of at most [`MAX_STEP_UP`], down drops of at most [`SAFE_DROP`], on
//! walkable slopes, without the body touching a wall. Stairs, ramps and
//! doorways need no markup: they are floors that pass those checks.
//!
//! The grid is never built in full. A* asks for the cells it expands, and
//! [`Nav`] keeps every answer for the rest of the map, so later routes over
//! the same ground cost only the search. Live servers run searches on
//! workers. Offline simulations retain deterministic per-tick budgeting.
use crate::sim::{MAX_STEP_UP, Range, STAND_HEIGHT, WALKABLE_NORMAL_Y, slope_lift};
use bevy::math::{Vec2, Vec3, Vec3Swizzles, vec3};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};

/// Grid spacing in metres. A 0.9 m doorway leaves a 0.4 m wide strip the
/// body's centre can pass through, so a cell centre always falls in it.
pub const CELL: f32 = 0.4;
/// The deepest drop a bot walks off. A fall starts to injure at 2 m
/// ([`crate::injury::Health::land`]); the margin covers momentum and slopes.
pub const SAFE_DROP: f32 = 1.8;
/// Spacing of the floor and clearance probes along a walk.
const PROBE: f32 = 0.2;
/// Collision probes (rays and body tests) all bots may spend on searching
/// in one server tick: about 2 to 3 ms in a release build. Expanding a cell
/// whose edges are known also counts as one.
pub const TICK_PROBES: usize = 3000;
/// Cells one search may expand before it gives up: on fresh ground about
/// 1.5 million probes, which the shared budget spreads over eight seconds.
pub const SEARCH_LIMIT: usize = 50_000;
/// How much the search favours cells towards the destination. Above 1 it
/// expands far fewer cells, for a route at most this much longer.
const GREED: f32 = 1.4;
/// The destination counts as reached within this horizontal distance.
pub const REACHED: f32 = 0.3;
/// A corner counts as reached within this horizontal distance.
const CORNER: f32 = 0.15;
/// How far ahead along the route line a walker aims, never past a corner.
const LOOKAHEAD: f32 = 0.6;
/// Room kept between a shortcut and the walls beside it, so a soldier who
/// drifts while turning does not catch an edge.
const MARGIN: f32 = 0.15;
/// The furthest a route looks ahead for a shortcut, in waypoints and metres.
const SHORTCUT: (usize, f32) = (8, 12.);
/// Destinations whose unreachable ground [`Nav`] remembers.
const CUT_OFF: usize = 32;
/// Height of a node key's floor steps, in metres.
const LEVEL: f32 = 0.05;

/// A grid cell at a floor height. The same column can hold several floors,
/// such as a street and the balcony above it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Node {
    x: i32,
    z: i32,
    level: i32,
}

impl Node {
    fn at(x: i32, z: i32, y: f32) -> Self {
        Self {
            x,
            z,
            level: (y / LEVEL).round() as i32,
        }
    }
}

/// The eight neighbours.
const DIRS: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

/// Why a route could not be planned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoRoute {
    /// No floor a soldier fits on at the destination or the start.
    Nowhere,
    /// The search ran out of reachable ground: nobody can walk there.
    Unreachable,
    /// The search hit [`SEARCH_LIMIT`] first.
    TooFar,
}

/// Work the searches did.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cost {
    pub searches: usize,
    pub expanded: usize,
    pub probes: usize,
}

/// The navigation grid of one map, filled in as bots search it.
pub struct Nav {
    workers: Option<Workers>,
    /// Probes all searches may spend per tick.
    budget: usize,
    /// The neighbour each cell reaches in each direction, once checked.
    edges: HashMap<(Node, u8), Option<(Node, f32)>>,
    /// How much room each cell leaves around a standing soldier.
    room: HashMap<Node, f32>,
    /// For a destination, by its first goal cell: the cells a search
    /// explored without reaching it, in full or up to [`SEARCH_LIMIT`].
    /// Searches from there are not tried again.
    cut_off: HashMap<Node, (HashSet<Node>, NoRoute)>,
    /// Probes left in this tick's budget.
    left: usize,
    /// Work done since the map loaded, and in the current tick.
    pub total: Cost,
    pub tick: Cost,
}

#[path = "nav_workers.rs"]
mod workers;
pub(crate) use workers::Pending;
use workers::Workers;

/// A search in progress. Keep it and call [`Nav::advance`] each tick until
/// it finishes.
pub struct Search {
    to: Vec3,
    /// The first goal cell, which names the destination in `Nav::cut_off`.
    key: Node,
    goals: HashMap<Node, ()>,
    open: BinaryHeap<Open>,
    came: HashMap<Node, (Option<Node>, f32, f32)>,
    expanded: usize,
    /// Cells expanded before the search gives up as [`NoRoute::TooFar`].
    limit: usize,
}

impl Default for Nav {
    fn default() -> Self {
        Self::with_budget(TICK_PROBES)
    }
}

impl Nav {
    /// A navigation grid whose searches spend at most `budget` probes per
    /// tick.
    pub fn with_budget(budget: usize) -> Self {
        Self {
            workers: None,
            budget,
            edges: HashMap::new(),
            room: HashMap::new(),
            cut_off: HashMap::new(),
            left: 0,
            total: Cost::default(),
            tick: Cost::default(),
        }
    }

    /// Starts a server tick: refills the shared probe budget.
    pub fn begin_tick(&mut self) {
        self.left = self.budget;
        self.tick = Cost::default();
    }

    /// Whether this tick's probe budget has run out.
    pub fn spent(&self) -> bool {
        self.left == 0
    }

    fn probe(&mut self) {
        self.tick.probes += 1;
        self.total.probes += 1;
        self.left = self.left.saturating_sub(1);
    }

    /// The walkable floor below `at`, from a step above `from_y` down to
    /// `reach_down` below it: its height and slope.
    fn floor(&mut self, map: &Range, at: Vec2, from_y: f32, reach_down: f32) -> Option<(f32, f32)> {
        self.probe();
        let top = vec3(at.x, from_y + MAX_STEP_UP + 0.02, at.y);
        let hit = map.ray(top, Vec3::NEG_Y, MAX_STEP_UP + 0.02 + reach_down)?;
        (hit.normal.y > WALKABLE_NORMAL_Y).then_some((hit.point.y, hit.normal.y))
    }

    fn fits(&mut self, map: &Range, feet: Vec3) -> bool {
        self.probe();
        map.fits(feet, STAND_HEIGHT)
    }

    /// Where a soldier walking from `from` straight towards `to` (in x and z)
    /// ends up, or None when a wall, a step too high, a drop too deep or a
    /// missing floor stops them. Steps are climbed the way `Player::slide`
    /// climbs them. With a `margin`, the walls must also leave that much room
    /// on either side.
    fn walk(&mut self, map: &Range, from: Vec3, to: Vec2, margin: f32) -> Option<f32> {
        let span = to - from.xz();
        let forward = span.normalize_or_zero();
        let (forward, side) = (
            vec3(forward.x, 0., forward.y),
            vec3(-forward.y, 0., forward.x),
        );
        let steps = (span.length() / PROBE).ceil().max(1.) as usize;
        let mut y = from.y;
        let mut last = from.xz();
        for i in 1..=steps {
            let at = from.xz() + span * (i as f32 / steps as f32);
            let next = vec3(at.x, y, at.y);
            if !map.in_bounds(next) {
                return None;
            }
            let (floor, slope) = self.floor(map, at, y, SAFE_DROP)?;
            // The capsule rests above the terrain even when walking
            // downhill. Without the lift, walkable slopes look blocked.
            let mut stand = floor + slope_lift(slope);
            if !self.fits(map, next.with_y(stand)) {
                // A walker meets the step at the first spot their body stops
                // fitting, which can lie between two samples. Their toes must
                // find its top from there, or they stop against it.
                let fine = ((at - last).length() / 0.04).ceil().max(1.) as usize;
                for k in 1..fine {
                    let edge = last.lerp(at, k as f32 / fine as f32);
                    let edge = vec3(edge.x, y, edge.y);
                    if !self.fits(map, edge) {
                        self.step_up(map, edge, forward, side, y, y)?;
                        break;
                    }
                }
                stand = self.step_up(map, next, forward, side, y, stand)?;
            }
            if margin > 0. {
                for offset in [side * margin, -side * margin] {
                    if !self.fits(map, next.with_y(stand) + offset) {
                        return None;
                    }
                }
            }
            y = stand;
            last = at;
        }
        Some(y)
    }

    /// The lowest step top, no higher than a step above `y`, that a body at
    /// `next` blocked at height `stand` can climb onto: probed ahead of it
    /// and to the sides, the way `Player::slide` probes.
    fn step_up(
        &mut self,
        map: &Range,
        next: Vec3,
        forward: Vec3,
        side: Vec3,
        y: f32,
        stand: f32,
    ) -> Option<f32> {
        let mut best: Option<f32> = None;
        for offset in [
            forward * 0.25,
            forward * 0.14,
            forward * 0.25 + side * 0.15,
            forward * 0.25 - side * 0.15,
            side * 0.24,
            -side * 0.24,
        ] {
            self.probe();
            let Some(top) = map
                .ray(
                    next.with_y(y) + offset + Vec3::Y * (MAX_STEP_UP + 0.02),
                    Vec3::NEG_Y,
                    MAX_STEP_UP + 0.04,
                )
                .filter(|h| h.normal.y > WALKABLE_NORMAL_Y)
            else {
                continue;
            };
            let top = top.point.y + slope_lift(top.normal.y);
            if top > stand
                && top <= y + MAX_STEP_UP + 0.02
                && best.is_none_or(|b| top < b)
                && self.fits(map, next.with_y(top))
            {
                best = Some(top);
            }
        }
        best
    }

    /// Whether a soldier at `from` can walk straight to `to`, with room to
    /// spare on either side.
    pub fn clear(&mut self, map: &Range, from: Vec3, to: Vec3) -> bool {
        self.walk(map, from, to.xz(), MARGIN)
            .is_some_and(|y| (y - to.y).abs() < 0.5)
    }

    /// How far a soldier standing at `feet` could shift in any of the four
    /// axis directions without touching anything: 0, 0.1, 0.2 or 0.3 m.
    fn room_at(&mut self, map: &Range, feet: Vec3) -> f32 {
        for room in [0.3, 0.2, 0.1] {
            let free = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z]
                .into_iter()
                .all(|d| self.fits(map, feet + d * room));
            if free {
                return room;
            }
        }
        0.
    }

    fn room(&mut self, map: &Range, node: Node, y: f32) -> f32 {
        if let Some(room) = self.room.get(&node) {
            return *room;
        }
        let room = self.room_at(map, centre(node.x, node.z, y));
        self.room.insert(node, room);
        room
    }

    /// The extra cost per metre of walking through a cell with `room`: a
    /// route keeps off walls where it can, since a soldier who brushes a
    /// corner while turning can catch on it.
    fn crowding(room: f32) -> f32 {
        match room {
            r if r >= 0.3 => 0.,
            r if r >= 0.2 => 0.3,
            r if r >= 0.1 => 1.,
            _ => 3.,
        }
    }

    /// Moves `at` sideways (across `along`) to the middle of the free space,
    /// by at most 0.3 m: through a doorway, the middle of the door.
    fn centred(&mut self, map: &Range, at: Vec3, along: Vec2) -> Vec3 {
        let across = Vec2::new(-along.y, along.x).normalize_or_zero();
        if across == Vec2::ZERO {
            return at;
        }
        let mut reach = [0.; 2];
        for (side, sign) in [1., -1.].into_iter().enumerate() {
            for step in 1..=6 {
                let offset = across * sign * 0.05 * step as f32;
                if !self.fits(map, at + vec3(offset.x, 0., offset.y)) {
                    break;
                }
                reach[side] = 0.05 * step as f32;
            }
        }
        let shift = across * (reach[0] - reach[1]) * 0.5;
        at + vec3(shift.x, 0., shift.y)
    }

    /// The cell reached from `node` (floor `y`) in direction `dir`.
    fn neighbour(&mut self, map: &Range, node: Node, y: f32, dir: u8) -> Option<(Node, f32)> {
        if let Some(edge) = self.edges.get(&(node, dir)) {
            return *edge;
        }
        let (dx, dz) = DIRS[dir as usize];
        let (x, z) = (node.x + dx, node.z + dz);
        let edge = self
            .walk(map, centre(node.x, node.z, y), centre(x, z, 0.).xz(), 0.)
            .map(|y| (Node::at(x, z, y), y));
        self.edges.insert((node, dir), edge);
        edge
    }

    /// Up to three cells near `at` that a soldier there walks to in a
    /// straight line, nearest first, with their floors.
    fn entries(&mut self, map: &Range, at: Vec3) -> Vec<(Node, f32)> {
        let (cx, cz) = ((at.x / CELL).floor() as i32, (at.z / CELL).floor() as i32);
        let mut cells: Vec<_> = (cx - 1..=cx + 1)
            .flat_map(|x| (cz - 1..=cz + 1).map(move |z| (x, z)))
            .map(|(x, z)| (x, z, centre(x, z, 0.).xz().distance(at.xz())))
            .collect();
        cells.sort_by(|a, b| a.2.total_cmp(&b.2));
        let mut found = vec![];
        for (x, z, _) in cells {
            if let Some(y) = self.walk(map, at, centre(x, z, 0.).xz(), 0.) {
                found.push((Node::at(x, z, y), y));
                if found.len() == 3 {
                    break;
                }
            }
        }
        found
    }

    /// The floor under `at` when a soldier fits there.
    fn settle(&mut self, map: &Range, at: Vec3) -> Option<Vec3> {
        let (y, slope) = self.floor(map, at.xz(), at.y, 3.)?;
        let feet = at.with_y(y + slope_lift(slope));
        self.fits(map, feet).then_some(feet)
    }

    /// Starts a search for a route from `from` to `to`.
    pub fn plan(&mut self, map: &Range, from: Vec3, to: Vec3) -> Result<Search, NoRoute> {
        self.tick.searches += 1;
        self.total.searches += 1;
        let to = self.settle(map, to).ok_or(NoRoute::Nowhere)?;
        let starts = self.entries(map, from);
        // Goal cells: those from which the destination is a straight walk.
        let mut goals = HashMap::new();
        for (node, y) in self.entries(map, to) {
            if self
                .walk(map, centre(node.x, node.z, y), to.xz(), 0.)
                .is_some_and(|back| (back - to.y).abs() < 0.5)
            {
                goals.insert(node, ());
            }
        }
        if starts.is_empty() || goals.is_empty() {
            return Err(NoRoute::Nowhere);
        }
        let key = *goals
            .keys()
            .min_by_key(|n| (n.x, n.z, n.level))
            .expect("a goal");
        if let Some((region, why)) = self.cut_off.get(&key)
            && starts.iter().all(|(n, _)| region.contains(n))
        {
            return Err(*why);
        }
        let mut search = Search {
            to,
            key,
            goals,
            open: BinaryHeap::new(),
            came: HashMap::new(),
            expanded: 0,
            limit: SEARCH_LIMIT,
        };
        for (node, y) in starts {
            let cost = centre(node.x, node.z, y).distance(from);
            search.came.insert(node, (None, cost, y));
            search.open.push(Open {
                estimate: cost + GREED * centre(node.x, node.z, y).distance(to),
                node,
            });
        }
        Ok(search)
    }

    /// Continues `search` until it finishes or this tick's budget runs out.
    /// None while it still needs more ticks.
    pub fn advance(
        &mut self,
        map: &Range,
        search: &mut Search,
    ) -> Option<Result<Vec<Vec3>, NoRoute>> {
        while !self.spent() {
            let Some(Open { node, .. }) = search.open.pop() else {
                return Some(Err(self.give_up(search, NoRoute::Unreachable)));
            };
            let (_, cost, y) = search.came[&node];
            if search.goals.contains_key(&node) {
                return Some(Ok(self.path(map, search, node)));
            }
            if search.expanded >= search.limit {
                return Some(Err(self.give_up(search, NoRoute::TooFar)));
            }
            search.expanded += 1;
            // Known ground costs no probes, but the search still takes time.
            self.left = self.left.saturating_sub(1);
            self.tick.expanded += 1;
            self.total.expanded += 1;
            let here = centre(node.x, node.z, y);
            for dir in 0..DIRS.len() as u8 {
                let Some((next, next_y)) = self.neighbour(map, node, y, dir) else {
                    continue;
                };
                let there = centre(next.x, next.z, next_y);
                let room = self.room(map, next, next_y);
                let total = cost + here.distance(there) * (1. + Self::crowding(room));
                if search.came.get(&next).is_none_or(|c| total < c.1 - 1e-4) {
                    search.came.insert(next, (Some(node), total, next_y));
                    search.open.push(Open {
                        estimate: total + GREED * there.distance(search.to),
                        node: next,
                    });
                }
            }
        }
        None
    }

    /// Remembers that the ground `search` explored does not lead to its
    /// destination.
    fn give_up(&mut self, search: &Search, why: NoRoute) -> NoRoute {
        if self.cut_off.len() >= CUT_OFF {
            self.cut_off.clear();
        }
        let region = search.came.keys().copied().collect();
        self.cut_off.insert(search.key, (region, why));
        why
    }

    /// Plans a whole route at once, ignoring the per-tick budget: for tests
    /// and tools.
    pub fn route(&mut self, map: &Range, from: Vec3, to: Vec3) -> Result<Route, NoRoute> {
        let mut search = self.plan(map, from, to)?;
        loop {
            self.left = usize::MAX;
            if let Some(found) = self.advance(map, &mut search) {
                return found.map(Route::new);
            }
        }
    }
}

impl Search {
    /// The destination.
    pub fn goal(&self) -> Vec3 {
        self.to
    }
}

impl Nav {
    /// The route ending at `last`: its cells, centred in narrow passages,
    /// reduced to the corners.
    fn path(&mut self, map: &Range, search: &Search, last: Node) -> Vec<Vec3> {
        let mut cells = vec![];
        let mut at = Some(last);
        while let Some(n) = at {
            let (prev, _, y) = search.came[&n];
            cells.push((n, centre(n.x, n.z, y)));
            at = prev;
        }
        cells.reverse();
        let mut path: Vec<Vec3> = (0..cells.len())
            .map(|i| {
                let (node, point) = cells[i];
                let before = cells[i.saturating_sub(1)].1;
                let after = cells[(i + 1).min(cells.len() - 1)].1;
                if self.room.get(&node).is_some_and(|r| *r < 0.3) {
                    self.centred(map, point, (after - before).xz())
                } else {
                    point
                }
            })
            .collect();
        path.push(search.to);
        // Keep only the corners: where the direction or the floor changes.
        let mut corners: Vec<Vec3> = vec![];
        for (i, &p) in path.iter().enumerate() {
            let turns = match (i.checked_sub(1).map(|j| path[j]), path.get(i + 1)) {
                (Some(a), Some(&b)) => {
                    let (d1, d2) = ((p - a).xz(), (b - p).xz());
                    d1.normalize_or_zero()
                        .perp_dot(d2.normalize_or_zero())
                        .abs()
                        > 0.02
                        || d1.dot(d2) < 0.
                        || (p.y - a.y).abs() > 0.01
                }
                _ => true,
            };
            if turns {
                corners.push(p);
            }
        }
        corners
    }
}

/// The centre of cell `(x, z)` at height `y`.
fn centre(x: i32, z: i32, y: f32) -> Vec3 {
    vec3((x as f32 + 0.5) * CELL, y, (z as f32 + 0.5) * CELL)
}

#[derive(PartialEq)]
struct Open {
    estimate: f32,
    node: Node,
}
impl Eq for Open {}
impl Ord for Open {
    fn cmp(&self, other: &Self) -> Ordering {
        other.estimate.total_cmp(&self.estimate)
    }
}
impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// A route being walked: waypoints at floor height, ending at the
/// destination.
#[derive(Clone, Debug)]
pub struct Route {
    pub waypoints: Vec<Vec3>,
    next: usize,
    /// The waypoint index a shortcut was last looked for from.
    looked: usize,
}

/// Where to walk next on a route.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steer {
    pub point: Vec3,
    /// A sharp turn is close: slow down so momentum does not carry the
    /// soldier wide into a wall.
    pub careful: bool,
}

impl Route {
    pub fn new(waypoints: Vec<Vec3>) -> Self {
        Self {
            waypoints,
            next: 1,
            looked: 0,
        }
    }

    /// The destination.
    pub fn goal(&self) -> Vec3 {
        *self.waypoints.last().unwrap()
    }

    /// The point to walk towards from `feet`: on the route line a little
    /// ahead, never past the next corner, so the walker keeps to the line
    /// instead of cutting corners into walls. Advances past corners reached,
    /// and takes a straight shortcut past later ones when there is room.
    /// None once the destination is reached.
    pub fn steer(&mut self, nav: &mut Nav, map: &Range, feet: Vec3) -> Option<Steer> {
        loop {
            let corner = *self.waypoints.get(self.next)?;
            let start = self.waypoints[self.next - 1];
            let (segment, offset) = ((corner - start).xz(), (feet - start).xz());
            let passed =
                segment.length_squared() > 1e-6 && offset.dot(segment) >= segment.length_squared();
            let close = (corner - feet).xz().length()
                < if self.next + 1 == self.waypoints.len() {
                    REACHED
                } else {
                    CORNER
                };
            if !(close || passed) || (corner.y - feet.y).abs() >= 1. {
                break;
            }
            self.next += 1;
        }
        if self.looked != self.next {
            self.looked = self.next;
            // Head straight for the farthest later corner in a clear line.
            let last = (self.next + SHORTCUT.0).min(self.waypoints.len() - 1);
            for j in (self.next + 1..=last).rev() {
                let point = self.waypoints[j];
                if point.distance(feet) <= SHORTCUT.1 && nav.clear(map, feet, point) {
                    self.waypoints.drain(self.next..j);
                    self.waypoints[self.next - 1] = feet;
                    self.looked = self.next;
                    break;
                }
            }
        }
        let corner = self.waypoints[self.next];
        let start = self.waypoints[self.next - 1];
        let segment = (corner - start).xz();
        let length = segment.length();
        let along = if length > 1e-3 {
            ((feet - start).xz().dot(segment) / length).clamp(0., length)
        } else {
            0.
        };
        let t = if length > 1e-3 {
            ((along + LOOKAHEAD) / length).min(1.)
        } else {
            1.
        };
        let point = start.lerp(corner, t);
        let careful = self.waypoints.get(self.next + 1).is_some_and(|&after| {
            let outbound = (after - corner).xz();
            length - along < 1.5
                && segment
                    .normalize_or_zero()
                    .dot(outbound.normalize_or_zero())
                    < 0.8
        });
        Some(Steer { point, careful })
    }

    /// The waypoint being walked to.
    pub fn heading(&self) -> Option<Vec3> {
        self.waypoints.get(self.next).copied()
    }

    /// The corner being walked to and the waypoint after it, when the
    /// route turns there rather than ends.
    pub fn corner_ahead(&self) -> Option<(Vec3, Vec3)> {
        Some((
            *self.waypoints.get(self.next)?,
            *self.waypoints.get(self.next + 1)?,
        ))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::net::Input;
    use crate::sim::{Level, Player};

    /// Walks a soldier along `route` with the real movement code, steering
    /// the way a bot does. The ticks it took, or None if they had not arrived
    /// after `ticks`.
    pub(crate) fn follow(
        nav: &mut Nav,
        map: &Range,
        player: &mut Player,
        route: &mut Route,
        ticks: usize,
    ) -> Option<usize> {
        for tick in 0..ticks {
            let Some(steer) = route.steer(nav, map, player.feet) else {
                return Some(tick);
            };
            let to = (steer.point - player.feet).xz();
            Input {
                movement: Vec2::new(0., if steer.careful { -0.5 } else { -1. }),
                yaw: (-to.x).atan2(-to.y),
                jog: !steer.careful && to.length() > 2.,
                ..Default::default()
            }
            .apply(player, map);
        }
        None
    }

    fn walked(map: &Range, from: Vec3, to: Vec3) -> (Route, Player) {
        let mut nav = Nav::default();
        let mut route = nav.route(map, from, to).expect("a route");
        let mut player = Player {
            feet: from,
            ..Default::default()
        };
        let mut walk = route.clone();
        let ticks = follow(&mut nav, map, &mut player, &mut walk, 64 * 40);
        assert!(
            ticks.is_some(),
            "stuck at {} on the way to {:?}; route {:?}",
            player.feet,
            walk.heading(),
            route.waypoints
        );
        route.next = 1;
        (route, player)
    }

    /// Flat ground with a wall that has one 0.9 m doorway, and a flight of
    /// stairs up to a platform.
    pub(super) fn yard() -> Range {
        let mut map = Range::default();
        map.block("dirt", vec3(0., -0.5, 0.), vec3(40., 1., 40.), 0);
        map.block("wall", vec3(-10.45, 1.5, -6.), vec3(20., 3., 0.3), 0);
        map.block("wall", vec3(10.45, 1.5, -6.), vec3(20., 3., 0.3), 0);
        for i in 0..8 {
            let rise = 0.18 * (i + 1) as f32;
            map.block(
                "stone",
                vec3(5.15 + 0.3 * i as f32, rise / 2., 3.),
                vec3(0.3, rise, 2.),
                0,
            );
        }
        map.block("stone", vec3(9.4, 0.72, 3.), vec3(4., 1.44, 2.), 0);
        map
    }

    #[test]
    fn a_route_through_a_doorway_is_walked_to_the_end() {
        let map = yard();
        let (from, to) = (vec3(8., 0., -10.), vec3(8., 0., -1.));
        let (route, player) = walked(&map, from, to);
        assert!(player.feet.distance(to) < 0.6, "{}", player.feet);
        // The wall leaves only the doorway, so the route bends through it.
        assert!(
            route
                .waypoints
                .windows(2)
                .any(|w| (w[0].z - -6.) * (w[1].z - -6.) <= 0.
                    && w[0].x.abs() < 1.
                    && w[1].x.abs() < 1.),
            "{:?}",
            route.waypoints
        );
    }

    #[test]
    fn a_route_climbs_stairs_to_a_platform() {
        let map = yard();
        let to = vec3(10., 1.44, 3.);
        let (_, player) = walked(&map, vec3(1., 0., 3.), to);
        assert!((player.feet.y - 1.44).abs() < 0.05, "{}", player.feet);
    }

    #[test]
    fn unreachable_and_impossible_destinations_are_rejected() {
        let mut map = Range::default();
        map.block("dirt", vec3(0., -0.5, 0.), vec3(30., 1., 30.), 0);
        // A walled pen around the start.
        for (at, size) in [
            (vec3(0., 1.5, -3.), vec3(6.3, 3., 0.3)),
            (vec3(0., 1.5, 3.), vec3(6.3, 3., 0.3)),
            (vec3(-3., 1.5, 0.), vec3(0.3, 3., 6.3)),
            (vec3(3., 1.5, 0.), vec3(0.3, 3., 6.3)),
        ] {
            map.block("wall", at, size, 0);
        }
        // A 3 m block with no way up.
        map.block("stone", vec3(10., 1.5, 10.), vec3(4., 3., 4.), 0);
        let mut nav = Nav::default();
        let out = vec3(8., 0., 0.);
        assert_eq!(
            nav.route(&map, Vec3::ZERO, out).err(),
            Some(NoRoute::Unreachable)
        );
        // Asked again from anywhere in the pen, the answer is remembered.
        let searched = nav.total.expanded;
        assert_eq!(
            nav.route(&map, vec3(1.5, 0., -1.), out).err(),
            Some(NoRoute::Unreachable)
        );
        assert_eq!(nav.total.expanded, searched);
        // The open ground outside is not cut off from the destination.
        assert!(nav.route(&map, vec3(-8., 0., 8.), out).is_ok());
        assert_eq!(
            nav.route(&map, out, vec3(10., 3., 10.)).err(),
            Some(NoRoute::Unreachable)
        );
        // Inside the block there is no floor to stand on at all.
        assert_eq!(
            nav.route(&map, out, vec3(10., 1., 10.)).err(),
            Some(NoRoute::Nowhere)
        );
        // Outside the pen the ground is open.
        assert!(nav.route(&map, out, vec3(-8., 0., 8.)).is_ok());
    }

    /// A converted map: a terrain hillside with a hut built from a collision
    /// trimesh, its only door facing downhill.
    pub(crate) fn hillside() -> Range {
        use crate::sim::maps::{TerrainMesh, Texture};
        let (cols, rows) = (11, 11);
        let heights = (0..rows)
            .flat_map(|r| (0..cols).map(move |_| r as f32 * 0.4))
            .collect();
        // A converted map is never the Range, whose walking area is fenced.
        let mut map = Range {
            3: Level::Castle,
            ..Default::default()
        };
        map.5.terrain = Some(TerrainMesh {
            origin: [-20., -20.],
            cell_size: 4.,
            cols,
            rows,
            heights,
            texture: Texture::Soil,
            color: 0xffffff,
            uv_scale: 6.,
            wear: Vec::new(),
        });
        // Walls of a 6 m hut centred on the origin, 4 m tall, sunk into the
        // slope; the south wall (z = 3) has a 1 m door at x in [-0.5, 0.5].
        let ground = |z: f32| (z + 20.) / 4. * 0.4;
        let mut verts = vec![];
        let mut tris = vec![];
        let mut wall = |a: Vec2, b: Vec2| {
            let base = verts.len() as u32;
            for (p, y) in [(a, -1.), (b, -1.), (b, 4.), (a, 4.)] {
                verts.push(vec3(p.x, ground(p.y) + y, p.y));
            }
            tris.push([base, base + 1, base + 2]);
            tris.push([base, base + 2, base + 3]);
        };
        let v = Vec2::new;
        wall(v(-3., -3.), v(3., -3.));
        wall(v(-3., -3.), v(-3., 3.));
        wall(v(3., -3.), v(3., 3.));
        wall(v(-3., 3.), v(-0.5, 3.));
        wall(v(0.5, 3.), v(3., 3.));
        map.5.collision_trimesh = Some(avian3d::prelude::Collider::trimesh(verts, tris));
        map
    }

    #[test]
    fn a_bot_can_route_downhill_to_a_mark_on_a_slope() {
        let mut map = hillside();
        // A 1 in 2 incline. At the terrain height the rounded foot of the
        // capsule clips the uphill side, both en route and at the mark.
        for h in &mut map.5.terrain.as_mut().unwrap().heights {
            *h *= 5.;
        }
        let from = vec3(9., 14. + slope_lift(1. / 1.25_f32.sqrt()), 8.);
        let to = vec3(9., 6., -8.);
        let (_, player) = walked(&map, from, to);
        assert!(player.feet.distance(to) < 0.6, "{}", player.feet);
    }

    #[test]
    fn a_route_on_a_converted_map_enters_the_hut_by_its_door() {
        let map = hillside();
        let height = |x: f32, z: f32| map.surface_height(x, z).unwrap();
        let from = vec3(0., height(0., -8.), -8.);
        let to = vec3(1.5, height(1.5, 0.), 0.);
        let (route, player) = walked(&map, from, to);
        assert!(player.feet.xz().distance(to.xz()) < 0.6, "{}", player.feet);
        let door = route
            .waypoints
            .windows(2)
            .any(|w| (w[0].z - 3.) * (w[1].z - 3.) <= 0. && w[0].x.abs() < 0.8);
        assert!(door, "{:?}", route.waypoints);
    }

    /// Routes between spawns on the bundled native maps are walked from one
    /// to the other with the real movement code. (On Castle the gates' 0.58 m
    /// thresholds take a jump, so spawns outside the walls cannot walk to
    /// those inside; those searches end as unreachable or at the limit.)
    #[test]
    fn routes_between_bundled_spawns_are_walked() {
        for (level, pairs) in [
            (Level::Embassy, &[(0, 1), (2, 3)][..]),
            (Level::Castle, &[(0, 3)][..]),
        ] {
            let map = level.build();
            let spawns: Vec<Vec3> = map
                .5
                .spawns
                .iter()
                .map(|[x, z]| vec3(*x, map.surface_height(*x, *z).unwrap_or(0.), *z))
                .collect();
            let mut nav = Nav::default();
            let mut walked = 0;
            for &(a, b) in pairs {
                let (a, b) = (spawns[a], spawns[b]);
                match nav.route(&map, a, b) {
                    Ok(mut route) => {
                        let mut player = Player {
                            feet: a,
                            ..Default::default()
                        };
                        let ticks = follow(&mut nav, &map, &mut player, &mut route, 64 * 120);
                        assert!(
                            ticks.is_some() && player.feet.distance(b) < 1.,
                            "{level:?}: stuck at {} on the way from {a} to {b}, heading {:?}",
                            player.feet,
                            route.heading()
                        );
                        walked += 1;
                    }
                    Err(NoRoute::Unreachable | NoRoute::TooFar) if level == Level::Castle => {}
                    Err(e) => panic!("{level:?}: {e:?} from {a} to {b}"),
                }
            }
            let expected = if level == Level::Castle {
                1
            } else {
                pairs.len()
            };
            assert_eq!(walked, expected, "{level:?}");
        }
    }
}
