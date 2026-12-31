//! Doors players open and close (#270).
//!
//! A door is a box solid on the map hung on a vertical hinge. The server owns
//! every door: a player in reach who looks at one asks to open or close it,
//! and the leaf turns a little each tick. Movement, sight and bullets all
//! meet the leaf where it stands, because it is an ordinary solid in
//! [`Range::0`] that the spatial index leaves out.
//!
//! A leaf never pushes a soldier. When its next step would touch a living
//! body, it waits where it is, so nobody is trapped or shoved into a wall.
use super::maps::DoorData;
use super::{DT, PLAYER_RADIUS, Player, Range, Solid};
use avian3d::prelude::Collider;
use bevy::prelude::*;

/// The solid name of every door leaf. Bullets treat it as wood.
pub const NAME: &str = "door";
/// How far from the eye a door can be used, in metres.
pub const REACH: f32 = 2.;
/// How long a leaf takes to swing fully open or shut, in seconds.
pub const SWING_SECS: f32 = 0.7;
/// The gap under a leaf, so it never scrapes the floor it turns over.
const FLOOR_GAP: f32 = 0.02;

/// A door on a live map and where its leaf stands.
#[derive(Clone, Debug)]
pub struct Door {
    pub hinge: Vec3,
    pub yaw: f32,
    /// Width, height and thickness of the leaf.
    pub size: Vec3,
    pub swing: f32,
    /// Whether the door starts each round open.
    pub starts_open: bool,
    /// Whether the client draws the leaf in plain paint instead of wood.
    pub painted: bool,
    /// The joinery the client draws on the leaf (#814).
    pub style: Option<super::maps::DoorStyle>,
    /// Whether the door never opens: nobody can use it.
    pub locked: bool,
    /// The leaf's index in [`Range::0`].
    pub solid: usize,
    /// How far open the leaf stands: 0 shut, 1 fully open.
    pub open: f32,
    /// Whether the leaf is opening (or open) rather than closing (or shut).
    pub opening: bool,
}

impl Door {
    /// The leaf's pose when it stands `open` of the way open.
    pub fn pose(&self, open: f32) -> Transform {
        let rotation = Quat::from_rotation_y(self.yaw + self.swing * open.clamp(0., 1.));
        let centre = vec3(self.size.x * 0.5, FLOOR_GAP + self.size.y * 0.5, 0.);
        Transform {
            translation: self.hinge + rotation * centre,
            rotation,
            scale: Vec3::ONE,
        }
    }

    /// Whether the leaf is moving, or would move once nothing is in its way.
    pub fn swinging(&self) -> bool {
        self.open != if self.opening { 1. } else { 0. }
    }

    /// The open fraction as a snapshot carries it.
    pub fn wire(&self) -> u8 {
        (self.open * 255.).round() as u8
    }
}

/// The leaves' states as one snapshot carries them, one byte per door.
pub type DoorStates = Vec<u8>;

impl Range {
    /// Adds a door from map data, shut or open as it starts a round.
    pub fn add_door(&mut self, d: &DoorData) {
        let door = Door {
            hinge: Vec3::from_array(d.hinge),
            yaw: d.yaw,
            size: Vec3::from_array(d.size),
            swing: d.swing,
            starts_open: d.open,
            painted: d.painted,
            style: d.style,
            locked: d.locked,
            solid: self.0.len(),
            open: if d.open { 1. } else { 0. },
            opening: d.open,
        };
        let size = door.size;
        use super::material::{Base, Material};
        let wood = if d.painted {
            Material::painted(Base::Wood)
        } else {
            Material::bare(Base::Wood)
        };
        self.0.push(Solid {
            name: NAME,
            material: d.material.unwrap_or(wood),
            pose: door.pose(door.open),
            size,
            color: d.color,
            // The client draws the leaf itself, as it moves.
            collision_only: true,
            disabled: false,
            collider: Collider::cuboid(size.x, size.y, size.z),
        });
        self.5.doors.push(door);
    }

    pub fn doors(&self) -> &[Door] {
        &self.5.doors
    }

    /// The door whose leaf `eye` looks at along `look`, within [`REACH`]
    /// and with nothing in between.
    pub fn door_at(&self, eye: Vec3, look: Vec3) -> Option<usize> {
        let hit = self.ray(eye, look.normalize_or_zero(), REACH)?;
        self.5
            .doors
            .iter()
            .position(|d| d.solid == hit.surface && !d.locked)
    }

    /// The door `p` would use: the one they look at, in reach. None while
    /// they are down.
    pub fn door_for(&self, p: &Player) -> Option<usize> {
        if p.health.hp == 0 {
            return None;
        }
        let look = Quat::from_rotation_y(p.yaw) * Quat::from_rotation_x(p.pitch) * Vec3::NEG_Z;
        self.door_at(p.eye(), look)
    }

    /// Opens a shut or closing door, or closes an open or opening one.
    pub fn use_door(&mut self, door: usize) {
        if let Some(d) = self.5.doors.get_mut(door).filter(|d| !d.locked) {
            d.opening = !d.opening;
        }
    }

    /// Uses each door in `used` once, however many soldiers used it on the
    /// same tick: the first one decides, and the rest agree with them.
    pub fn use_doors(&mut self, used: &[usize]) {
        for (i, &door) in used.iter().enumerate() {
            if !used[..i].contains(&door) {
                self.use_door(door);
            }
        }
    }

    /// Turns every swinging leaf one tick, unless the step would touch one
    /// of `bodies` (feet and height), which the leaf waits for. Returns the
    /// doors that moved.
    pub fn swing_doors(&mut self, bodies: &[(Vec3, f32)]) -> Vec<usize> {
        let step = DT / SWING_SECS;
        let mut moved = vec![];
        for i in 0..self.5.doors.len() {
            let door = &self.5.doors[i];
            if !door.swinging() {
                continue;
            }
            let target = if door.opening { 1. } else { 0. };
            let next = if door.opening {
                (door.open + step).min(target)
            } else {
                (door.open - step).max(target)
            };
            let pose = door.pose(next);
            let solid = &self.0[door.solid];
            let leaf = Solid {
                name: NAME,
                material: solid.material,
                pose,
                size: solid.size,
                color: solid.color,
                collision_only: true,
                disabled: false,
                collider: solid.collider.clone(),
            };
            let blocked = bodies.iter().any(|&(feet, height)| {
                let body = Collider::capsule(PLAYER_RADIUS, height - 2. * PLAYER_RADIUS);
                Self::body_touches(&leaf, &body, feet + Vec3::Y * height * 0.5, height)
            });
            if blocked {
                continue;
            }
            let solid = door.solid;
            self.5.doors[i].open = next;
            self.0[solid].pose = pose;
            moved.push(i);
        }
        moved
    }

    /// Every door's leaf, as a snapshot carries it.
    pub fn door_states(&self) -> DoorStates {
        self.5.doors.iter().map(Door::wire).collect()
    }

    /// Stands every leaf where the server says it is. A list for another
    /// map is ignored.
    pub fn set_door_states(&mut self, states: &[u8]) {
        if states.len() != self.5.doors.len() {
            return;
        }
        for (i, &state) in states.iter().enumerate() {
            let open = f32::from(state) / 255.;
            let door = &mut self.5.doors[i];
            if open != door.open {
                door.opening = open > door.open;
            }
            door.open = open;
            let pose = door.pose(open);
            let solid = door.solid;
            self.0[solid].pose = pose;
        }
    }

    /// Returns every door to how it starts a round.
    pub fn reset_doors(&mut self) {
        for i in 0..self.5.doors.len() {
            let door = &mut self.5.doors[i];
            door.opening = door.starts_open;
            door.open = if door.starts_open { 1. } else { 0. };
            let pose = door.pose(door.open);
            let solid = door.solid;
            self.0[solid].pose = pose;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Player, STAND_HEIGHT};

    /// A wall across z = -3 with a 1 m doorway from x = 0 to x = 1, hung with
    /// a door hinged at x = 0 that swings away from the player at the origin.
    fn hall() -> Range {
        let mut map = Range::default();
        map.block("ground", vec3(0., -0.5, 0.), vec3(40., 1., 40.), 0);
        map.block("wall", vec3(-5.5, 1.5, -3.), vec3(11., 3., 0.2), 0);
        map.block("wall", vec3(6.5, 1.5, -3.), vec3(11., 3., 0.2), 0);
        map.add_door(&DoorData {
            hinge: [0., 0., -3.],
            yaw: 0.,
            size: [1., 2.1, 0.05],
            swing: std::f32::consts::FRAC_PI_2,
            open: false,
            color: 0x6b4a2b,
            painted: false,
            style: None,
            locked: false,
            material: None,
        });
        map
    }

    #[test]
    fn a_locked_door_stays_shut_and_is_not_offered() {
        let mut map = hall();
        map.5.doors[0].locked = true;
        assert_eq!(map.door_at(vec3(0.5, 1.6, -1.5), Vec3::NEG_Z), None);
        map.use_door(0);
        swing(&mut map, &[], FULL);
        assert_eq!(map.doors()[0].open, 0.);
        assert!(!map.fits(vec3(0.5, 0., -3.), STAND_HEIGHT));
    }

    fn swing(map: &mut Range, bodies: &[(Vec3, f32)], ticks: usize) {
        for _ in 0..ticks {
            map.swing_doors(bodies);
        }
    }

    const FULL: usize = (SWING_SECS / DT) as usize + 2;

    #[test]
    fn a_shut_door_blocks_walking_sight_and_shots_and_an_open_one_does_not() {
        let mut map = hall();
        let eye = vec3(0.5, 1.6, 0.);
        let through = vec3(0.5, 1.6, -6.) - eye;
        assert!(!map.fits(vec3(0.5, 0., -3.), STAND_HEIGHT));
        let hit = map.ray(eye, through.normalize(), 10.).unwrap();
        assert_eq!(hit.name, NAME);
        // Looking at it from in reach picks it.
        assert_eq!(map.door_at(vec3(0.5, 1.6, -1.5), Vec3::NEG_Z), Some(0));
        assert_eq!(map.door_at(eye, Vec3::NEG_Z), None, "out of reach");
        map.use_door(0);
        swing(&mut map, &[], FULL);
        assert_eq!(map.doors()[0].open, 1.);
        assert!(map.fits(vec3(0.5, 0., -3.), STAND_HEIGHT));
        assert!(map.ray(eye, through.normalize(), 10.).is_none());
        // A player walks through the doorway.
        let mut p = Player {
            feet: vec3(0.5, 0., -1.),
            ..default()
        };
        for _ in 0..64 * 2 {
            p.walk(&map, Vec2::NEG_Y, false, DT);
        }
        assert!(p.feet.z < -4., "stopped at {}", p.feet);
    }

    #[test]
    fn a_leaf_waits_for_a_soldier_in_its_way_and_never_pushes_them() {
        let mut map = hall();
        map.use_door(0);
        // Someone stands where the leaf swings, just past the doorway.
        let feet = vec3(0.3, 0., -3.6);
        swing(&mut map, &[(feet, STAND_HEIGHT)], FULL);
        let open = map.doors()[0].open;
        assert!(open > 0. && open < 1., "{open}");
        assert!(map.fits(feet, STAND_HEIGHT), "the leaf moved into them");
        // Once they step aside it swings on.
        swing(&mut map, &[(vec3(3., 0., -6.), STAND_HEIGHT)], FULL);
        assert_eq!(map.doors()[0].open, 1.);
    }

    #[test]
    fn using_a_door_again_turns_it_back_and_a_reset_shuts_it() {
        let mut map = hall();
        map.use_door(0);
        swing(&mut map, &[], 10);
        let half = map.doors()[0].open;
        map.use_door(0);
        swing(&mut map, &[], 1);
        assert!(map.doors()[0].open < half);
        map.use_door(0);
        swing(&mut map, &[], FULL);
        map.reset_doors();
        assert_eq!(map.doors()[0].open, 0.);
        assert!(!map.fits(vec3(0.5, 0., -3.), STAND_HEIGHT));
    }

    #[test]
    fn two_soldiers_using_a_door_on_one_tick_turn_it_once() {
        let mut map = hall();
        map.use_doors(&[0, 0]);
        assert!(map.doors()[0].opening);
        map.use_doors(&[0, 0, 0]);
        assert!(!map.doors()[0].opening);
    }

    #[test]
    fn a_client_stands_its_leaves_where_the_snapshot_says() {
        let mut server = hall();
        let mut client = hall();
        server.use_door(0);
        swing(&mut server, &[], 12);
        client.set_door_states(&server.door_states());
        let (a, b) = (
            server.0[server.doors()[0].solid].pose,
            client.0[client.doors()[0].solid].pose,
        );
        assert!(a.translation.distance(b.translation) < 0.01);
        assert!(client.doors()[0].opening);
        // A state list for another map is ignored.
        client.set_door_states(&[0, 0]);
        assert!(client.doors()[0].open > 0.);
    }
}
