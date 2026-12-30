//! What a team of bots knows about the map beyond a single life: which
//! areas somebody on the team has looked at recently, and the raised
//! positions worth watching from. Bots are re-created on respawn, so the
//! server keeps one [`Intel`] per team and hands it to every bot it ticks.
//!
//! Only the team's own eyes feed it. It never records an opponent.

use crate::nav::{Nav, Pending};
use crate::net::DT;
use crate::sim::{Range, STAND_HEIGHT, WALKABLE_NORMAL_Y};
use bevy::math::{Quat, Vec2, Vec3, Vec3Swizzles};
use std::collections::HashMap;

/// Side of a square area the team tracks, in metres.
pub(crate) const AREA: f32 = 6.;
/// An area unchecked this long, in seconds, is as stale as one never seen.
pub(crate) const STALE_SECS: f32 = 60.;
/// Ticks between two looks by the same soldier.
const LOOK_TICKS: u32 = 16;
/// How far a look reaches, in metres.
const LOOK_RANGE: f32 = 35.;
/// Map samples tried for raised positions before the search stops.
const SAMPLE_LIMIT: u32 = 900;
/// Raised positions kept: all that a route reaches, and the best of
/// those not yet checked.
const VANTAGE_CAP: usize = 24;
const UNCHECKED_CAP: usize = 96;
/// A position stands at least this far, in metres, above the ground around it.
pub(crate) const MIN_RISE: f32 = 1.4;
/// How far out, in metres, the ground around a position is measured.
const RISE_REACH: f32 = 9.;
/// The furthest view a position is credited with, in metres.
const VIEW_REACH: f32 = 40.;
/// A claim on a raised position lapses after this many ticks, so a bot
/// that dies on the way does not keep it from the team.
const CLAIM_TICKS: u32 = 64 * 25;
/// Unreachable goals and rejected positions remembered for the map.
const DEAD_END_CAP: usize = 256;
/// A position is checked from where a teammate stood at most this far
/// away, in metres.
const CHECK_REACH: f32 = 40.;
/// Cells a reach check may expand. An unreachable roof fails quickly
/// instead of flooding the whole map.
const CHECK_CELLS: usize = 6_000;

/// A raised position: higher than the ground around it, with a long view
/// and ideally a parapet to kneel behind.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Vantage {
    pub at: Vec3,
    /// Horizontal direction of the longest view.
    pub look: Vec3,
    /// 0 to 1, from height gained, open view and a parapet.
    pub quality: f32,
    /// Nobody on the team takes this position before this tick.
    pub rest_until: u32,
    /// The bot on its way to it or holding it, and when that claim lapses.
    pub holder: Option<(u64, u32)>,
    /// A route from a spawn reaches it. Bots only use reached positions:
    /// many raised surfaces are roofs nobody can climb onto.
    pub reached: bool,
}

impl Vantage {
    pub(crate) fn free(&self, tick: u32, id: u64) -> bool {
        self.reached
            && self.quality > 0.
            && tick >= self.rest_until
            && self
                .holder
                .is_none_or(|(h, until)| h == id || tick >= until)
    }
}

#[derive(Default)]
pub(crate) struct Intel {
    pub tick: u32,
    started: bool,
    round: Option<u64>,
    /// The tick somebody last looked over each area.
    checked: HashMap<(i32, i32), u32>,
    pub vantages: Vec<Vantage>,
    samples: u32,
    rng: u64,
    /// Horizontal extent to sample and the height range of its floors.
    extent: Option<(Vec2, Vec2, f32, f32)>,
    dead_ends: Vec<Vec3>,
    /// The route search checking whether a position can be reached.
    checking: Option<(Vec3, Pending)>,
    /// Where teammates have stood, one per area and floor: walkable
    /// ground every route check can start from.
    footholds: HashMap<(i32, i32, i32), Vec3>,
}

fn cell(p: Vec3) -> (i32, i32) {
    ((p.x / AREA).floor() as i32, (p.z / AREA).floor() as i32)
}

impl Intel {
    /// Call once per server tick before any bot on the team thinks. A new
    /// round forgets what was checked and who holds which position, but
    /// keeps the map knowledge. Replace the whole value on a map change.
    pub(crate) fn begin_tick(&mut self, map: &Range, round: u64) {
        if !self.started {
            self.started = true;
            self.rng = 0x51ED_2701_A3C4_9B85;
            self.extent = extent(map);
        }
        if self.round != Some(round) {
            self.round = Some(round);
            self.checked.clear();
            for v in &mut self.vantages {
                v.rest_until = 0;
                v.holder = None;
            }
        }
        self.tick = self.tick.wrapping_add(1);
        if self.samples < SAMPLE_LIMIT {
            self.samples += 1;
            self.sample(map);
        }
    }

    /// Call once per server tick after every bot on the team has thought,
    /// so route checks only use what the bots left of the search budget.
    /// One check at a time, from where a teammate stood near the best
    /// position not yet checked.
    pub(crate) fn end_tick(&mut self, map: &Range, nav: &mut Nav) {
        if let Some((at, pending)) = &mut self.checking {
            let at = *at;
            let Some(answer) = nav.poll(map, pending) else {
                return;
            };
            self.checking = None;
            match answer {
                Ok(_) => {
                    if let Some(v) = self.vantages.iter_mut().find(|v| v.at == at) {
                        v.reached = true;
                    }
                }
                Err(_) => self.reject(at),
            }
        }
        // The best unchecked position with a foothold nearby.
        let Some((at, from)) = self.vantages.iter().filter(|v| !v.reached).find_map(|v| {
            let from = self.foothold_near(v.at)?;
            Some((v.at, from))
        }) else {
            return;
        };
        match nav.request_within(map, from, at, CHECK_CELLS) {
            Some(Ok(pending)) => self.checking = Some((at, pending)),
            Some(Err(_)) => self.reject(at),
            // The queue is full: try again next tick.
            None => {}
        }
    }

    fn foothold_near(&self, at: Vec3) -> Option<Vec3> {
        self.footholds
            .values()
            .filter(|p| p.xz().distance(at.xz()) <= CHECK_REACH)
            .min_by(|a, b| a.distance_squared(at).total_cmp(&b.distance_squared(at)))
            .copied()
    }

    /// Drop a position no route reaches and never consider it again.
    fn reject(&mut self, at: Vec3) {
        self.vantages.retain(|v| v.at != at);
        self.dead_end(at);
    }

    /// A teammate looks around: mark the area they stand in and those
    /// their view reaches across, stopping at the first wall. Each soldier
    /// looks every [`LOOK_TICKS`], staggered by `id`.
    pub(crate) fn observe(&mut self, map: &Range, id: u64, feet: Vec3, eye: Vec3, forward: Vec3) {
        if !(self.tick.wrapping_add(id as u32)).is_multiple_of(LOOK_TICKS) {
            return;
        }
        let now = self.tick;
        self.checked.insert(cell(eye), now);
        let (x, z) = cell(feet);
        let floor = (feet.y / 2.5).floor() as i32;
        if let std::collections::hash_map::Entry::Vacant(e) = self.footholds.entry((x, z, floor)) {
            e.insert(feet);
            // Somebody stood here, so it can be reached.
            if !self.is_dead_end(feet)
                && let Some(v) = vantage(map, feet)
            {
                self.add(Vantage { reached: true, ..v });
            }
        }
        let flat = forward.with_y(0.).normalize_or(Vec3::NEG_Z);
        for turn in [-0.6_f32, -0.3, 0., 0.3, 0.6] {
            let dir = Quat::from_rotation_y(turn) * flat;
            let reach = map
                .ray(eye, dir, LOOK_RANGE)
                .map_or(LOOK_RANGE, |h| eye.distance(h.point));
            let steps = (reach / (AREA * 0.5)) as usize;
            for i in 1..=steps {
                self.checked
                    .insert(cell(eye + dir * (i as f32 * AREA * 0.5)), now);
            }
        }
    }

    /// Seconds since anyone on the team looked over the area around `p`,
    /// up to [`STALE_SECS`].
    pub(crate) fn staleness(&self, p: Vec3) -> f32 {
        let (x, z) = cell(p);
        let mut sum = 0.;
        for (dx, dz, w) in [(0, 0, 2.), (1, 0, 1.), (-1, 0, 1.), (0, 1, 1.), (0, -1, 1.)] {
            sum += w * self
                .checked
                .get(&(x + dx, z + dz))
                .map_or(STALE_SECS, |&t| {
                    (self.tick.wrapping_sub(t) as f32 * DT).min(STALE_SECS)
                });
        }
        sum / 6.
    }

    /// Remember a goal no route reaches, so the team stops trying it.
    pub(crate) fn dead_end(&mut self, at: Vec3) {
        if self.is_dead_end(at) {
            return;
        }
        if self.dead_ends.len() >= DEAD_END_CAP {
            self.dead_ends.remove(0);
        }
        self.dead_ends.push(at);
        for v in &mut self.vantages {
            if v.at.distance_squared(at) < 9. {
                v.quality = 0.;
            }
        }
    }

    pub(crate) fn is_dead_end(&self, at: Vec3) -> bool {
        self.dead_ends.iter().any(|d| d.distance_squared(at) < 9.)
    }

    fn at(&mut self, at: Vec3) -> Option<&mut Vantage> {
        self.vantages
            .iter_mut()
            .find(|v| v.at.distance_squared(at) < 1.)
    }

    /// Reserve the position at `at` for bot `id` while it walks there.
    pub(crate) fn claim(&mut self, at: Vec3, id: u64) {
        let until = self.tick.wrapping_add(CLAIM_TICKS);
        if let Some(v) = self.at(at) {
            v.holder = Some((id, until));
        }
    }

    /// Let go of a position and keep the whole team off it for `rest`
    /// seconds, so nobody settles in to camp there.
    pub(crate) fn release(&mut self, at: Vec3, id: u64, rest: f32) {
        let until = self.tick.wrapping_add((rest / DT) as u32);
        if let Some(v) = self.at(at)
            && v.holder.is_none_or(|(h, _)| h == id)
        {
            v.holder = None;
            v.rest_until = v.rest_until.max(until);
        }
    }

    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Try one random column of the map for raised positions, on every
    /// floor down through it.
    fn sample(&mut self, map: &Range) {
        let Some((lo, hi, top, bottom)) = self.extent else {
            return;
        };
        let x = lo.x + (hi.x - lo.x) * self.rand();
        let z = lo.y + (hi.y - lo.y) * self.rand();
        let mut y = top;
        for _ in 0..8 {
            if y <= bottom {
                break;
            }
            let from = Vec3::new(x, y, z);
            let Some(hit) = map.ray(from, Vec3::NEG_Y, y - bottom) else {
                break;
            };
            // Started inside a slab: step down through it.
            if from.y - hit.point.y < 0.02 {
                y -= 0.3;
                continue;
            }
            if hit.normal.y > WALKABLE_NORMAL_Y {
                let feet = hit.point + Vec3::Y * crate::sim::slope_lift(hit.normal.y);
                if map.in_bounds(feet) && map.fits(feet + Vec3::Y * 0.02, STAND_HEIGHT) {
                    self.assess(map, feet);
                }
            }
            y = hit.point.y - 0.3;
        }
    }

    fn assess(&mut self, map: &Range, feet: Vec3) {
        if self.is_dead_end(feet) {
            return;
        }
        if let Some(v) = vantage(map, feet) {
            self.add(v);
        }
    }

    fn add(&mut self, v: Vantage) {
        if let Some(near) = self
            .vantages
            .iter_mut()
            .find(|o| o.at.distance_squared(v.at) < 16.)
        {
            // Keep a checked position: replacing it would restart the check.
            if (v.quality > near.quality || v.reached) && near.holder.is_none() && !near.reached {
                if self.checking.as_ref().is_some_and(|(at, _)| *at == near.at) {
                    self.checking = None;
                }
                *near = Vantage {
                    rest_until: near.rest_until,
                    ..v
                };
            }
            return;
        }
        self.vantages.push(v);
        self.vantages
            .sort_by(|a, b| b.quality.total_cmp(&a.quality));
        // Never drop a position a route reaches for one not yet checked.
        let (mut reached, mut unchecked) = (0, 0);
        self.vantages.retain(|v| {
            if v.reached {
                reached += 1;
                reached <= VANTAGE_CAP
            } else {
                unchecked += 1;
                unchecked <= UNCHECKED_CAP
            }
        });
        if let Some((at, _)) = &self.checking
            && !self.vantages.iter().any(|v| v.at == *at)
        {
            self.checking = None;
        }
    }
}

/// The map area to sample: the minimap when there is one, otherwise the
/// spawns with a margin. Floors are searched from well above the highest
/// spawn to well below the lowest.
fn extent(map: &Range) -> Option<(Vec2, Vec2, f32, f32)> {
    let spawns: Vec<Vec3> = map
        .5
        .spawns
        .iter()
        .chain(&map.5.fallback_spawns)
        .map(|&[x, z]| map.spawn_point(x, z).unwrap_or(Vec3::new(x, 0., z)))
        .collect();
    let (low, high) = spawns
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, h), s| (l.min(s.y), h.max(s.y)));
    if let Some(m) = &map.5.minimap {
        let min = Vec2::from(m.min);
        let max = min + Vec2::from(m.span);
        let (low, high) = if spawns.is_empty() {
            (0., 0.)
        } else {
            (low, high)
        };
        return Some((min.min(max), min.max(max), high + 18., low - 15.));
    }
    if spawns.is_empty() {
        return None;
    }
    let margin = Vec2::splat(25.);
    let lo = spawns.iter().fold(Vec2::MAX, |a, s| a.min(s.xz())) - margin;
    let hi = spawns.iter().fold(Vec2::MIN, |a, s| a.max(s.xz())) + margin;
    Some((lo, hi, high + 18., low - 15.))
}

/// Rate `feet` as a raised position, or `None` when it is not one: it must
/// stand [`MIN_RISE`] above most of the ground [`RISE_REACH`] around it
/// and see out some way.
pub(crate) fn vantage(map: &Range, feet: Vec3) -> Option<Vantage> {
    let eye = feet + Vec3::Y * 1.55;
    let knee = feet + Vec3::Y * 0.9;
    let mut grounds = Vec::with_capacity(8);
    let mut views = [0_f32; 8];
    let mut parapet = false;
    for (i, view) in views.iter_mut().enumerate() {
        let dir = Quat::from_rotation_y(i as f32 * std::f32::consts::FRAC_PI_4) * Vec3::NEG_Z;
        let out = feet + dir * RISE_REACH;
        if let Some(hit) = map.ray(out.with_y(feet.y + 0.5), Vec3::NEG_Y, 30.) {
            grounds.push(hit.point.y);
        }
        let down = (dir + Vec3::NEG_Y * 0.1).normalize();
        *view = map
            .ray(eye, down, VIEW_REACH)
            .map_or(VIEW_REACH, |h| eye.distance(h.point));
        if *view > 8. && map.ray(knee, dir, 1.3).is_some() {
            parapet = true;
        }
    }
    if grounds.len() < 4 {
        return None;
    }
    grounds.sort_by(f32::total_cmp);
    let rise = feet.y - grounds[grounds.len() / 2];
    if rise < MIN_RISE {
        return None;
    }
    let open = views.iter().sum::<f32>() / (8. * VIEW_REACH);
    if open < 0.25 {
        return None;
    }
    let best = (0..8).max_by(|&a, &b| views[a].total_cmp(&views[b]))?;
    let look = Quat::from_rotation_y(best as f32 * std::f32::consts::FRAC_PI_4) * Vec3::NEG_Z;
    Some(Vantage {
        at: feet,
        look,
        quality: (rise.min(6.) / 6.) * 0.5 + open * 0.35 + if parapet { 0.15 } else { 0. },
        rest_until: 0,
        holder: None,
        reached: false,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use bevy::math::vec3;

    /// A 3 m tower east of the origin on open ground, with or without
    /// stairs up its west side.
    pub(crate) fn tower(stairs: bool) -> Range {
        let mut map = Range::default();
        map.block("dirt", vec3(0., -0.5, 0.), vec3(80., 1., 80.), 0);
        map.block("stone", vec3(10., 1.53, 0.), vec3(4., 3.06, 4.), 0);
        if stairs {
            for i in 0..17 {
                let rise = 0.18 * (i + 1) as f32;
                map.block(
                    "stone",
                    vec3(3.06 + 0.3 * i as f32, rise / 2., 0.),
                    // A little overlap, so no seam opens between steps.
                    vec3(0.32, rise, 2.),
                    0,
                );
            }
        }
        map
    }

    pub(crate) const TOP: Vec3 = vec3(10., 3.06, 0.);

    impl Intel {
        /// Look this tick, whatever the stagger.
        pub(crate) fn look_now(&mut self, map: &Range, feet: Vec3, forward: Vec3) {
            let id = (LOOK_TICKS - self.tick % LOOK_TICKS) as u64;
            self.observe(map, id, feet, feet + Vec3::Y * 1.6, forward);
        }
    }

    #[test]
    fn a_look_freshens_what_it_sees_until_the_round_ends() {
        let map = tower(false);
        let mut intel = Intel::default();
        intel.begin_tick(&map, 0);
        let (ahead, behind) = (vec3(-10., 0., -20.), vec3(-10., 0., 20.));
        assert_eq!(intel.staleness(ahead), STALE_SECS);
        intel.look_now(&map, vec3(-10., 0., 0.), Vec3::NEG_Z);
        assert!(intel.staleness(ahead) < STALE_SECS * 0.5);
        assert_eq!(intel.staleness(behind), STALE_SECS);
        // The look ages, then a new round forgets it.
        let fresh = intel.staleness(ahead);
        for _ in 0..64 * 10 {
            intel.begin_tick(&map, 0);
        }
        assert!(intel.staleness(ahead) > fresh + 3.);
        intel.begin_tick(&map, 1);
        assert_eq!(intel.staleness(ahead), STALE_SECS);
    }

    #[test]
    fn a_tower_top_is_a_vantage_and_open_ground_is_not() {
        let map = tower(false);
        let v = vantage(&map, TOP).expect("tower top");
        assert!(v.quality > 0.5, "{v:?}");
        assert!(vantage(&map, vec3(-10., 0., 0.)).is_none());
    }

    #[test]
    fn a_released_position_rests_the_team_and_a_lapsed_claim_frees_it() {
        let map = tower(false);
        let mut intel = Intel::default();
        intel.begin_tick(&map, 0);
        intel.vantages.push(Vantage {
            reached: true,
            ..vantage(&map, TOP).unwrap()
        });
        let free = |intel: &Intel, tick, id| intel.vantages[0].free(tick, id);
        intel.claim(TOP, 1);
        let now = intel.tick;
        assert!(free(&intel, now, 1) && !free(&intel, now, 2));
        assert!(free(&intel, now + CLAIM_TICKS, 2), "a claim lapses");
        intel.release(TOP, 1, 40.);
        let back = now + (40. / DT) as u32;
        assert!(!free(&intel, back - 1, 1) && free(&intel, back, 2));
        // A new round lifts the rest.
        intel.begin_tick(&map, 1);
        assert!(free(&intel, intel.tick, 2));
        intel.dead_end(TOP + Vec3::X);
        assert!(!free(&intel, u32::MAX, 2), "a dead end nearby spoils it");
    }

    /// Checks the tower top from where a teammate stood at its foot.
    fn checked(map: &Range) -> Intel {
        let mut intel = Intel::default();
        let mut nav = Nav::default();
        intel.begin_tick(map, 0);
        intel.look_now(map, vec3(-2., 0., 0.), Vec3::X);
        intel.assess(map, TOP);
        assert!(intel.vantages.iter().any(|v| !v.reached));
        for _ in 0..64 * 5 {
            nav.begin_tick();
            intel.begin_tick(map, 0);
            intel.end_tick(map, &mut nav);
            if intel.vantages.iter().all(|v| v.reached) {
                break;
            }
        }
        intel
    }

    #[test]
    fn only_a_position_a_route_reaches_is_used() {
        let intel = checked(&tower(true));
        assert!(
            intel
                .vantages
                .iter()
                .any(|v| v.reached && v.at.distance(TOP) < 4.)
        );
        let intel = checked(&tower(false));
        assert!(intel.vantages.iter().all(|v| v.at.distance(TOP) >= 4.));
        assert!(intel.is_dead_end(TOP), "the bare roof is remembered");
    }
}
