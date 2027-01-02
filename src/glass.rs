//! Glass windows that shots pass through and break (#366).
//!
//! A pane is a thin box solid on the map that the server owns, like a door.
//! While it is whole it stops walkers and blasts, and a bullet passes
//! through it, keeping [`Pane::retention`] of its energy. Each bullet that
//! crosses it costs it one point of health. At zero the pane breaks: its solid
//! leaves the world, so the opening is clear for movement, sight and shots.
//! Players and bots see through a whole pane, as through an open window.
//!
//! The server sends every pane's state, two bits a pane, in a reliable
//! `Reply::Panes` whenever one changes and once to each joiner, and replays
//! record it each frame. So clients and late joiners draw the same windows,
//! and the shards fly the way the breaking shot went.
use super::maps::WindowData;
use super::{Range, Solid};
use avian3d::prelude::Collider;
use bevy::prelude::*;

/// The solid name of every pane.
pub const NAME: &str = "window";
/// Where a broken pane's solid waits, far below every map, so that no ray
/// or body ever meets it.
const GONE: Vec3 = Vec3::new(0., -10_000., 0.);
/// How far a frag blast breaks the panes around it, in metres.
pub const BLAST_REACH: f32 = 6.;

/// How a pane stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Whole,
    /// Hit, but still whole: reinforced glass with health left.
    Cracked,
    /// Broken. `outward` is true when the shards flew towards the pane's
    /// local +Z, its front.
    Broken { outward: bool },
}

impl State {
    fn wire(self) -> u8 {
        match self {
            State::Whole => 0,
            State::Cracked => 1,
            State::Broken { outward: true } => 2,
            State::Broken { outward: false } => 3,
        }
    }

    fn from_wire(bits: u8) -> Self {
        match bits & 3 {
            0 => State::Whole,
            1 => State::Cracked,
            2 => State::Broken { outward: true },
            _ => State::Broken { outward: false },
        }
    }

    pub fn broken(self) -> bool {
        matches!(self, State::Broken { .. })
    }
}

/// A window pane on a live map.
#[derive(Clone, Debug)]
pub struct Pane {
    /// Where the pane stands while it is whole.
    pub pose: Transform,
    /// Width, height and thickness, along the pane's local X, Y and Z.
    pub size: Vec3,
    pub color: u32,
    /// The hits it takes to break.
    pub toughness: u8,
    /// Hits left before it breaks.
    pub health: u8,
    /// The share of a bullet's energy left once it passes through.
    pub retention: f32,
    pub state: State,
    /// The pane's index in [`Range::0`].
    pub solid: usize,
}

impl Pane {
    /// The pane's front, its local +Z, in the world.
    pub fn normal(&self) -> Vec3 {
        self.pose.rotation * Vec3::Z
    }
}

/// Every pane's state as `Reply::Panes` carries it: two bits a pane, four
/// panes a byte.
pub type PaneStates = Vec<u8>;

impl Range {
    /// Adds a whole window pane from map data.
    pub fn add_window(&mut self, w: &WindowData) {
        let size = Vec3::from_array(w.size);
        let pose = Transform {
            translation: Vec3::from_array(w.pos),
            rotation: Quat::from_array(w.rot).normalize(),
            scale: Vec3::ONE,
        };
        let pane = Pane {
            pose,
            size,
            color: w.color,
            toughness: w.health,
            health: w.health,
            retention: w.retention,
            state: State::Whole,
            solid: self.0.len(),
        };
        self.0.push(Solid {
            name: NAME,
            material: super::material::Material::named(NAME),
            pose,
            size,
            color: w.color,
            // The client draws the glass itself, and hides it once broken.
            collision_only: true,
            disabled: false,
            collider: Collider::cuboid(size.x, size.y, size.z),
        });
        self.5.panes.push(pane);
    }

    pub fn panes(&self) -> &[Pane] {
        &self.5.panes
    }

    /// The pane whose solid is `solid`, if it is one.
    pub fn pane_of(&self, solid: usize) -> Option<usize> {
        if self.0.get(solid).is_none_or(|s| s.name != NAME) {
            return None;
        }
        self.5.panes.iter().position(|p| p.solid == solid)
    }

    /// A bullet travelling along `ray` passes through pane `i`, which loses
    /// one point of health and breaks at zero. True if it broke.
    pub fn strike_pane(&mut self, i: usize, ray: Vec3) -> bool {
        let Some(pane) = self.5.panes.get_mut(i) else {
            return false;
        };
        if pane.state.broken() {
            return false;
        }
        pane.health = pane.health.saturating_sub(1);
        if pane.health > 0 {
            pane.state = State::Cracked;
            return false;
        }
        let outward = ray.dot(pane.normal()) >= 0.;
        self.set_pane(i, State::Broken { outward });
        true
    }

    /// Breaks every whole pane within [`BLAST_REACH`] of a blast at `at`,
    /// the shards flying away from it. Returns how many broke.
    pub fn blast_panes(&mut self, at: Vec3) -> usize {
        let mut broke = 0;
        for i in 0..self.5.panes.len() {
            let pane = &self.5.panes[i];
            if pane.state.broken() {
                continue;
            }
            // The nearest point of the pane's face to the blast.
            let local = pane.pose.rotation.inverse() * (at - pane.pose.translation);
            let half = pane.size * 0.5;
            let nearest = local.clamp(-half, half);
            if local.distance(nearest) > BLAST_REACH {
                continue;
            }
            let outward = local.z < 0.;
            self.set_pane(i, State::Broken { outward });
            broke += 1;
        }
        broke
    }

    /// Stands pane `i` as `state`: a broken pane's solid leaves the world,
    /// and a whole one's returns.
    fn set_pane(&mut self, i: usize, state: State) {
        let pane = &mut self.5.panes[i];
        pane.state = state;
        if state.broken() {
            pane.health = 0;
        } else if state == State::Whole {
            pane.health = pane.toughness;
        } else {
            pane.health = pane
                .health
                .clamp(1, pane.toughness.saturating_sub(1).max(1));
        }
        let pose = if state.broken() {
            Transform::from_translation(GONE)
        } else {
            pane.pose
        };
        let solid = pane.solid;
        self.0[solid].pose = pose;
    }

    /// Every pane's state, as `Reply::Panes` carries it.
    pub fn pane_states(&self) -> PaneStates {
        let mut out = vec![0; self.5.panes.len().div_ceil(4)];
        for (i, pane) in self.5.panes.iter().enumerate() {
            out[i / 4] |= pane.state.wire() << (2 * (i % 4));
        }
        out
    }

    /// Stands every pane as the server says. A list for another map is
    /// ignored.
    pub fn set_pane_states(&mut self, states: &[u8]) {
        if states.len() != self.5.panes.len().div_ceil(4) {
            return;
        }
        for i in 0..self.5.panes.len() {
            let state = State::from_wire(states[i / 4] >> (2 * (i % 4)));
            if state != self.5.panes[i].state {
                self.set_pane(i, state);
            }
        }
    }

    /// Makes every pane whole again, as a new match starts.
    pub fn reset_panes(&mut self) {
        for i in 0..self.5.panes.len() {
            self.set_pane(i, State::Whole);
        }
    }

    /// The first solid a look from `origin` along `dir` meets within
    /// `limit`, seeing through whole glass as through an open window.
    pub fn sight_ray(&self, origin: Vec3, dir: Vec3, limit: f32) -> Option<super::Hit> {
        let mut from = origin;
        let mut left = limit;
        // A sight line crosses only a few panes; stop looking after many.
        for _ in 0..8 {
            let hit = self.ray(from, dir, left)?;
            if self.pane_of(hit.surface).is_none() {
                return Some(hit);
            }
            let step = from.distance(hit.point) + 0.02;
            left -= step;
            if left <= 0. {
                return None;
            }
            from += dir * step;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::injury::{Body, resolve};
    use crate::sim::{MUZZLE, Player, STAND_HEIGHT, Shot};

    /// A wall across z = -3 with a 1 m square opening from x = 0 to 1 and
    /// y = 1 to 2, glazed with `health` and `retention`.
    fn hall(health: u8, retention: f32) -> Range {
        let mut map = Range::default();
        map.block("ground", vec3(0., -0.5, 0.), vec3(40., 1., 40.), 0);
        map.block("wall", vec3(-5.5, 1.5, -3.), vec3(11., 3., 0.2), 0);
        map.block("wall", vec3(6.5, 1.5, -3.), vec3(11., 3., 0.2), 0);
        map.block("wall", vec3(0.5, 0.5, -3.), vec3(1., 1., 0.2), 0);
        map.block("wall", vec3(0.5, 2.5, -3.), vec3(1., 1., 0.2), 0);
        map.add_window(&WindowData {
            pos: [0.5, 1.5, -3.],
            rot: [0., 0., 0., 1.],
            size: [1., 1., 0.02],
            color: 0x3b5e68,
            health,
            retention,
        });
        map
    }

    /// A shot from 3 m in front of the glass, straight through its middle.
    fn shot_through(map: &Range) -> Shot {
        map.shoot(vec3(0.5, 1.5, 0.), Quat::IDENTITY, MUZZLE)
    }

    #[test]
    fn whole_glass_stops_walkers_and_shows_what_is_behind_it() {
        let map = hall(1, 0.9);
        let eye = vec3(0.5, 1.5, 0.);
        let hit = map.ray(eye, Vec3::NEG_Z, 10.).unwrap();
        assert_eq!(hit.name, NAME);
        assert!(map.sight_ray(eye, Vec3::NEG_Z, 10.).is_none());
        // The wall beside the window still blocks the view.
        let wall = map.sight_ray(vec3(-2., 1.5, 0.), Vec3::NEG_Z, 10.).unwrap();
        assert_eq!(wall.name, "wall");
        // Nobody walks or leans through whole glass.
        let mut solid = Range::default();
        solid.add_window(&WindowData {
            pos: [0., 1., -3.],
            rot: [0., 0., 0., 1.],
            size: [2., 2., 0.02],
            color: 0,
            health: 1,
            retention: 0.9,
        });
        assert!(!solid.fits(vec3(0., 0., -3.), STAND_HEIGHT));
    }

    #[test]
    fn the_breaking_shot_keeps_most_of_its_damage_and_leaves_a_clear_opening() {
        // Zeroing on the pane instead of the far wall changes the height
        // at 6 m. Keep both paths inside the lowered ready stance's chest.
        let target = || Player {
            feet: vec3(0.5, 0.36, -6.),
            ..default()
        };
        // Through open air first, for the full wound.
        let mut open = hall(1, 0.9);
        open.strike_pane(0, Vec3::NEG_Z);
        let mut full = target();
        let mut shot = shot_through(&open);
        let hit = resolve(
            &mut open,
            &mut shot,
            [(1, Body::player(&full), &mut full.health)].into_iter(),
        );
        assert_eq!(hit, Some(1));
        assert_eq!(full.health.last, Some(crate::injury::Region::Chest));
        let lost_in_air = 100 - full.health.hp;

        let mut map = hall(1, 0.9);
        let mut through = target();
        let mut shot = shot_through(&map);
        let hit = resolve(
            &mut map,
            &mut shot,
            [(1, Body::player(&through), &mut through.health)].into_iter(),
        );
        assert_eq!(hit, Some(1), "the round passes the glass");
        assert_eq!(shot.entry.map(|h| h.name), Some(NAME));
        assert_eq!(through.health.last, full.health.last);
        let lost_through = 100 - through.health.hp;
        assert!(
            lost_through < lost_in_air && lost_through as f32 >= lost_in_air as f32 * 0.8,
            "{lost_through} through glass, {lost_in_air} through air"
        );
        // The pane broke away from the shooter and left the opening clear.
        assert_eq!(map.panes()[0].state, State::Broken { outward: false });
        let eye = vec3(0.5, 1.5, 0.);
        assert!(map.ray(eye, Vec3::NEG_Z, 10.).is_none());
        let mut next = shot_through(&map);
        resolve(&mut map, &mut next, std::iter::empty());
        assert!(
            next.entry.is_none() && next.hit.is_none(),
            "no glass is left"
        );
    }

    #[test]
    fn reinforced_glass_cracks_until_its_last_hit() {
        let mut map = hall(3, 0.5);
        for hit in 1..=3 {
            let mut shot = shot_through(&map);
            resolve(&mut map, &mut shot, std::iter::empty());
            assert_eq!(shot.entry.map(|h| h.name), Some(NAME), "shot {hit}");
            let state = map.panes()[0].state;
            if hit < 3 {
                assert_eq!(state, State::Cracked, "shot {hit}");
                assert!(map.ray(vec3(0.5, 1.5, 0.), Vec3::NEG_Z, 10.).is_some());
            } else {
                assert!(state.broken());
            }
        }
    }

    #[test]
    fn a_body_in_front_of_the_glass_takes_the_round_and_the_pane_stays_whole() {
        let mut map = hall(1, 0.9);
        let mut front = Player {
            feet: vec3(0.5, 0.7, -1.5),
            ..default()
        };
        let mut shot = shot_through(&map);
        let hit = resolve(
            &mut map,
            &mut shot,
            [(1, Body::player(&front), &mut front.health)].into_iter(),
        );
        assert_eq!(hit, Some(1));
        assert_eq!(map.panes()[0].state, State::Whole);
    }

    #[test]
    fn a_blast_breaks_nearby_panes_outward_and_a_new_match_mends_them() {
        let mut map = hall(4, 0.9);
        assert_eq!(map.blast_panes(vec3(0.5, 1., -3. - BLAST_REACH - 1.)), 0);
        assert_eq!(map.blast_panes(vec3(0.5, 1., -5.)), 1);
        assert_eq!(map.panes()[0].state, State::Broken { outward: true });
        assert!(map.ray(vec3(0.5, 1.5, 0.), Vec3::NEG_Z, 10.).is_none());
        map.reset_panes();
        assert_eq!(map.panes()[0].state, State::Whole);
        assert_eq!(map.panes()[0].health, 4);
        assert_eq!(
            map.ray(vec3(0.5, 1.5, 0.), Vec3::NEG_Z, 10.)
                .map(|h| h.name),
            Some(NAME)
        );
    }

    #[test]
    fn a_client_stands_its_panes_as_the_snapshot_says() {
        let mut server = hall(2, 0.9);
        for x in [2., 3., 4., 5., 6.] {
            server.add_window(&WindowData {
                pos: [x, 1.5, -10.],
                rot: [0., 0., 0., 1.],
                size: [0.5, 0.5, 0.02],
                color: 0,
                health: 1,
                retention: 0.9,
            });
        }
        let mut client = server.clone_panes_for_test();
        server.strike_pane(0, Vec3::NEG_Z);
        server.strike_pane(2, Vec3::Z);
        server.strike_pane(5, Vec3::NEG_Z);
        let states = server.pane_states();
        assert_eq!(states.len(), 2, "six panes pack into two bytes");
        client.set_pane_states(&states);
        let got: Vec<_> = client.panes().iter().map(|p| p.state).collect();
        let want: Vec<_> = server.panes().iter().map(|p| p.state).collect();
        assert_eq!(got, want);
        assert_eq!(got[0], State::Cracked);
        assert_eq!(got[2], State::Broken { outward: true });
        assert_eq!(got[5], State::Broken { outward: false });
        let broken = client.panes()[2].solid;
        assert!(client.0[broken].pose.translation.y < -1000.);
        // A list for another map is ignored, and a mended list restores it.
        client.set_pane_states(&[0]);
        assert!(client.panes()[2].state.broken());
        client.set_pane_states(&[0, 0]);
        assert!(client.panes().iter().all(|p| p.state == State::Whole));
        assert_eq!(client.0[broken].pose, client.panes()[2].pose);
    }

    impl Range {
        /// A second map with the same panes, standing whole.
        fn clone_panes_for_test(&self) -> Range {
            let mut copy = Range::default();
            for p in self.panes() {
                copy.add_window(&WindowData {
                    pos: p.pose.translation.to_array(),
                    rot: p.pose.rotation.to_array(),
                    size: p.size.to_array(),
                    color: p.color,
                    health: p.toughness,
                    retention: p.retention,
                });
            }
            copy
        }
    }
}
