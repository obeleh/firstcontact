//! Props that bullets set turning (#851, #852).
//!
//! A spinner is a group of the map's box solids that turn together about an
//! axle: a noughts-and-crosses block, or the playground's carousel. A bullet
//! that meets one of its solids gives it a kick, the harder the further from
//! the axle it hits and the more square it hits, so a block clipped on its
//! edge whirls while one hit near its axle barely turns. Bearing friction and
//! drag then bring it to rest wherever it stops.
//!
//! The server owns every spinner, as it owns the doors. The solids are
//! ordinary solids in [`Range::0`] that the spatial index tests on every
//! query, so movement, sight and shots meet them where they stand. A spinner
//! that would turn into a living body, or into another spinner, bounces back
//! instead.
//!
//! Turning follows from the state alone, so a client that knows a spinner's
//! angle and speed turns it the same way the server does. The server sends
//! every spinner's exact state in a reliable `Reply::Spins` only when
//! something the client cannot foresee happens: a shot, a body in the way,
//! or a new round. Between those the client turns them itself.
use super::maps::SpinnerData;
use super::{DT, PLAYER_RADIUS, Range, Solid};
use avian3d::prelude::Collider;
use bevy::prelude::*;

/// The most spinners a map may have.
pub const MAX_SPINNERS: usize = 32;
/// The momentum of a rifle bullet at the muzzle, in kg m/s: four grams at
/// 900 m/s. A hit hands the spinner all the momentum the bullet has left.
pub const MOMENTUM: f32 = 3.6;
/// The fastest a spinner turns, in radians a second.
pub const MAX_SPEED: f32 = 60.;
/// Air and bearing drag: the share of its speed a spinner loses a second.
const DRAG: f32 = 0.3;
/// The share of its speed a spinner keeps, reversed, when it bounces off a
/// body or another spinner.
const BOUNCE: f32 = 0.3;
/// Below this speed a bounce stops the spinner instead.
const REST: f32 = 0.2;
/// Lifts the body test off the ground, so that a soldier standing on a
/// spinner, such as on the carousel's deck, never holds it still.
const STANDING: f32 = 0.03;

/// A spinner on a live map and how it stands.
#[derive(Clone, Debug)]
pub struct Spinner {
    /// The model node the client turns with it.
    pub node: String,
    pub pivot: Vec3,
    /// The axle, a unit vector. A positive speed turns the spinner
    /// anticlockwise looking down the axle.
    pub axis: Vec3,
    /// Moment of inertia about the axle, in kg m².
    pub inertia: f32,
    /// Bearing friction, in radians a second, each second.
    pub friction: f32,
    /// The solids that turn with it, and how each stands at rest.
    pub solids: Vec<(usize, Transform)>,
    /// How far any of its solids reaches from the pivot.
    pub radius: f32,
    /// How far it stands turned from rest, in radians.
    pub angle: f32,
    /// How fast it turns, in radians a second.
    pub speed: f32,
}

impl Spinner {
    /// A solid's pose with the spinner turned `angle` from rest.
    fn pose(&self, rest: &Transform, angle: f32) -> Transform {
        let turn = Quat::from_axis_angle(self.axis, angle);
        Transform {
            translation: self.pivot + turn * (rest.translation - self.pivot),
            rotation: (turn * rest.rotation).normalize(),
            scale: rest.scale,
        }
    }
}

/// Every spinner's state as `Reply::Spins` carries it.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SpinStates {
    /// Counts the events a client cannot foresee, so the server knows when
    /// a client needs telling.
    pub epoch: u32,
    /// Each spinner's angle and speed.
    pub states: Vec<(f32, f32)>,
}

impl Range {
    /// Adds a spinner from map data. It claims the solids already on the
    /// map whose centres lie on its axle: within `reach` of the line and
    /// `length / 2` of the pivot along it, named `solid` if given.
    pub fn add_spinner(&mut self, d: &SpinnerData) {
        let pivot = Vec3::from_array(d.pivot);
        let axis = Vec3::from_array(d.axis).normalize_or(Vec3::Y);
        let claimed = |s: &Solid| {
            let offset = s.pose.translation - pivot;
            let along = offset.dot(axis);
            along.abs() <= d.length * 0.5
                && (offset - axis * along).length() <= d.reach
                && d.solid.as_deref().is_none_or(|name| s.name == name)
        };
        let taken: Vec<usize> = self
            .5
            .spinners
            .iter()
            .flat_map(|s| s.solids.iter().map(|&(i, _)| i))
            .collect();
        let solids: Vec<(usize, Transform)> = (self.0.iter().enumerate())
            .filter(|&(i, s)| {
                claimed(s)
                    && !taken.contains(&i)
                    && !self
                        .5
                        .scene_objects
                        .values()
                        .any(|object| object.solid == i)
            })
            .map(|(i, s)| (i, s.pose))
            .collect();
        let radius = solids
            .iter()
            .map(|&(i, pose)| pose.translation.distance(pivot) + self.0[i].size.length() * 0.5)
            .fold(0., f32::max);
        for &(i, _) in &solids {
            self.6.mark_moving(i);
        }
        self.5.spinners.push(Spinner {
            node: d.node.clone(),
            pivot,
            axis,
            inertia: d.inertia,
            friction: d.friction,
            solids,
            radius,
            angle: 0.,
            speed: 0.,
        });
    }

    pub fn spinners(&self) -> &[Spinner] {
        &self.5.spinners
    }

    /// The spinner that turns solid `solid`, if any.
    pub fn spinner_of(&self, solid: usize) -> Option<usize> {
        (self.5.spinners.iter()).position(|s| s.solids.iter().any(|&(i, _)| i == solid))
    }

    /// A bullet travelling along `ray` with `energy` of a muzzle round's
    /// energy meets spinner `i` at `point`. It turns the spinner by the
    /// angular momentum it carries about the axle.
    pub fn strike_spinner(&mut self, i: usize, point: Vec3, ray: Vec3, energy: f32) {
        let Some(s) = self.5.spinners.get_mut(i) else {
            return;
        };
        let lever = (point - s.pivot).cross(ray.normalize_or_zero()).dot(s.axis);
        let kick = lever * MOMENTUM * energy.max(0.) / s.inertia;
        if kick.is_finite() && kick != 0. {
            s.speed = (s.speed + kick).clamp(-MAX_SPEED, MAX_SPEED);
            self.5.spin_epoch = self.5.spin_epoch.wrapping_add(1);
        }
    }

    /// Turns every moving spinner one tick and slows it. A spinner whose
    /// step would touch one of `bodies` (feet and height) or another
    /// spinner bounces back instead.
    pub fn spin_spinners(&mut self, bodies: &[(Vec3, f32)]) {
        for i in 0..self.5.spinners.len() {
            let s = &self.5.spinners[i];
            if s.speed == 0. {
                continue;
            }
            let next = (s.angle + s.speed * DT).rem_euclid(std::f32::consts::TAU);
            let moved: Vec<Solid> = (s.solids.iter())
                .map(|&(k, rest)| Solid {
                    pose: s.pose(&rest, next),
                    collider: self.0[k].collider.clone(),
                    ..self.0[k]
                })
                .collect();
            let touches_body = bodies.iter().any(|&(feet, height)| {
                let height = height - STANDING;
                let body = Collider::capsule(PLAYER_RADIUS, height - 2. * PLAYER_RADIUS);
                let centre = feet + Vec3::Y * (STANDING + height * 0.5);
                s.pivot.distance(centre) <= s.radius + height
                    && moved
                        .iter()
                        .any(|m| Self::body_touches(m, &body, centre, height))
            });
            let touches_spinner = !touches_body
                && (self.5.spinners.iter().enumerate())
                    .filter(|&(j, o)| j != i && o.pivot.distance(s.pivot) <= o.radius + s.radius)
                    .flat_map(|(_, o)| o.solids.iter().map(|&(j, _)| &self.0[j]))
                    .any(|other| moved.iter().any(|m| boxes_meet(m, other)));
            let s = &mut self.5.spinners[i];
            if touches_body || touches_spinner {
                s.speed = if s.speed.abs() * BOUNCE < REST {
                    0.
                } else {
                    -s.speed * BOUNCE
                };
                if touches_body {
                    self.5.spin_epoch = self.5.spin_epoch.wrapping_add(1);
                }
                continue;
            }
            s.angle = next;
            let slowed = s.speed * (1. - DRAG * DT);
            let rubbed = slowed.abs() - s.friction * DT;
            s.speed = if rubbed > 0. {
                rubbed.copysign(slowed)
            } else {
                0.
            };
            for (&(k, _), m) in s.solids.iter().zip(moved) {
                self.0[k].pose = m.pose;
            }
        }
    }

    /// Every spinner's state, as `Reply::Spins` carries it.
    pub fn spin_states(&self) -> SpinStates {
        SpinStates {
            epoch: self.5.spin_epoch,
            states: self.5.spinners.iter().map(|s| (s.angle, s.speed)).collect(),
        }
    }

    /// Stands every spinner as the server says. A list for another map,
    /// or with a value out of range, is ignored.
    pub fn set_spin_states(&mut self, states: &[(f32, f32)]) {
        let sane = |&(angle, speed): &(f32, f32)| {
            angle.is_finite() && speed.is_finite() && speed.abs() <= MAX_SPEED
        };
        if states.len() != self.5.spinners.len() || !states.iter().all(sane) {
            return;
        }
        for (i, &(angle, speed)) in states.iter().enumerate() {
            self.turn_spinner(i, angle);
            self.5.spinners[i].speed = speed;
        }
    }

    /// Stops every spinner at rest, as a round starts.
    pub fn reset_spinners(&mut self) {
        for i in 0..self.5.spinners.len() {
            self.turn_spinner(i, 0.);
            self.5.spinners[i].speed = 0.;
        }
        self.5.spin_epoch = self.5.spin_epoch.wrapping_add(1);
    }

    /// Stands spinner `i` turned `angle` from rest.
    fn turn_spinner(&mut self, i: usize, angle: f32) {
        let s = &mut self.5.spinners[i];
        s.angle = angle;
        let s = &self.5.spinners[i];
        for &(solid, rest) in &s.solids {
            self.0[solid].pose = s.pose(&rest, angle);
        }
    }
}

/// Whether two box solids overlap, after a bounding-sphere reject.
fn boxes_meet(a: &Solid, b: &Solid) -> bool {
    let reach = (a.size.length() + b.size.length()) * 0.5;
    if a.pose.translation.distance(b.pose.translation) > reach {
        return false;
    }
    avian3d::collision::collider::contact_query::intersection_test(
        &a.collider,
        a.pose.translation,
        a.pose.rotation,
        &b.collider,
        b.pose.translation,
        b.pose.rotation,
    )
    .unwrap_or(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::STAND_HEIGHT;

    /// A ground slab and a 0.4 m block on a horizontal axle along +Z at
    /// (0, 1, 0), standing on its narrow side, and a spare block beside it.
    fn board() -> Range {
        let mut map = Range::default();
        map.block("ground", vec3(0., -0.5, 0.), vec3(40., 1., 40.), 0);
        map.block("wood", vec3(0., 1., 0.), vec3(0.2, 0.4, 0.3), 0);
        map.block("metal", vec3(0., 1., 0.), vec3(0.04, 0.04, 1.), 0);
        map.add_spinner(&block(1.));
        map
    }

    fn block(y: f32) -> SpinnerData {
        SpinnerData {
            node: "block".into(),
            pivot: [0., y, 0.],
            axis: [0., 0., 1.],
            reach: 0.05,
            length: 0.3,
            solid: Some("wood".into()),
            inertia: 0.05,
            friction: 3.,
        }
    }

    fn spin(map: &mut Range, ticks: usize) {
        for _ in 0..ticks {
            map.spin_spinners(&[]);
        }
    }

    #[test]
    fn a_spinner_claims_only_the_named_solids_on_its_axle() {
        let map = board();
        assert_eq!(map.spinners().len(), 1);
        assert_eq!(
            map.spinners()[0]
                .solids
                .iter()
                .map(|&(i, _)| i)
                .collect::<Vec<_>>(),
            [1]
        );
        assert_eq!(map.spinner_of(1), Some(0));
        assert_eq!(map.spinner_of(2), None);
    }

    #[test]
    fn a_hit_further_from_the_axle_spins_faster_and_the_side_hit_picks_the_way() {
        let kick = |y: f32| {
            let mut map = board();
            // A shot travelling along -X meets the block's face at height y.
            map.strike_spinner(0, vec3(0.1, y, 0.), Vec3::NEG_X, 1.);
            map.spinners()[0].speed
        };
        let (high, low, centre, near) = (kick(1.15), kick(0.85), kick(1.), kick(1.05));
        assert!(high > 0. && low < 0., "{high} {low}");
        assert!((high + low).abs() < 1e-4, "{high} {low}");
        assert_eq!(centre, 0.);
        assert!(high > near * 2.5 && near > 0., "{high} {near}");
        // A spent round barely turns it.
        let mut map = board();
        map.strike_spinner(0, vec3(0.1, 1.15, 0.), Vec3::NEG_X, 0.1);
        assert!((map.spinners()[0].speed - high * 0.1).abs() < 1e-4);
        // A shot along the axle cannot turn it.
        let mut map = board();
        map.strike_spinner(0, vec3(0., 1.15, 0.15), Vec3::NEG_Z, 1.);
        assert_eq!(map.spinners()[0].speed, 0.);
    }

    #[test]
    fn a_spinning_block_turns_its_solid_and_comes_to_rest() {
        let mut map = board();
        map.strike_spinner(0, vec3(0.1, 1.15, 0.), Vec3::NEG_X, 1.);
        let start = map.spinners()[0].speed;
        assert!(start > 5., "{start}");
        spin(&mut map, 16);
        let s = &map.spinners()[0];
        assert!(s.angle > 0.1 && s.speed < start, "{} {}", s.angle, s.speed);
        let expected = Quat::from_rotation_z(s.angle);
        assert!(map.0[1].pose.rotation.angle_between(expected) < 1e-4);
        assert_eq!(map.0[1].pose.translation, vec3(0., 1., 0.));
        // The axle it turns on stays put.
        assert_eq!(map.0[2].pose, Transform::from_translation(vec3(0., 1., 0.)));
        // It stops within a few seconds, and stays where it stopped.
        spin(&mut map, 64 * 6);
        let s = &map.spinners()[0];
        assert_eq!(s.speed, 0.);
        let rest = s.angle;
        spin(&mut map, 64);
        assert_eq!(map.spinners()[0].angle, rest);
        // Shots and sight meet the block where it stands.
        let hit = map.ray(vec3(3., 1., 0.), Vec3::NEG_X, 5.).unwrap();
        assert_eq!(hit.surface, 1);
        // A new round stands it as it began.
        map.reset_spinners();
        assert_eq!(map.spinners()[0].angle, 0.);
        assert_eq!(map.0[1].pose, Transform::from_translation(vec3(0., 1., 0.)));
    }

    #[test]
    fn a_client_told_the_state_turns_the_same_as_the_server() {
        let mut server = board();
        let mut client = board();
        server.strike_spinner(0, vec3(0.1, 1.15, 0.), Vec3::NEG_X, 0.8);
        spin(&mut server, 5);
        let told = server.spin_states();
        assert_eq!(told.epoch, 1);
        client.set_spin_states(&told.states);
        for _ in 0..200 {
            server.spin_spinners(&[]);
            client.spin_spinners(&[]);
            assert_eq!(
                server.spin_states(),
                SpinStates {
                    epoch: 1,
                    ..client.spin_states()
                }
            );
            assert_eq!(server.0[1].pose, client.0[1].pose);
        }
        // A list for another map changes nothing.
        client.set_spin_states(&[(1., 1.), (2., 2.)]);
        assert_eq!(server.0[1].pose, client.0[1].pose);
    }

    #[test]
    fn a_spinner_bounces_off_a_body_and_off_another_spinner() {
        let mut map = board();
        map.strike_spinner(0, vec3(0.1, 1.15, 0.), Vec3::NEG_X, 1.);
        let speed = map.spinners()[0].speed;
        // Someone stands with their chest against the block.
        let body = [(vec3(0.36, 0., 0.), STAND_HEIGHT)];
        let before = map.0[1].pose;
        map.spin_spinners(&body);
        assert_eq!(map.0[1].pose, before);
        assert!((map.spinners()[0].speed + speed * BOUNCE).abs() < 1e-4);
        assert_eq!(map.spin_states().epoch, 2);

        // A second block 0.41 m above is in reach of the first's corners.
        let mut map = board();
        map.block("wood", vec3(0., 1.41, 0.), vec3(0.2, 0.4, 0.3), 0);
        map.add_spinner(&block(1.41));
        assert_eq!(map.spinners()[1].solids.len(), 1);
        map.strike_spinner(0, vec3(0.1, 1.15, 0.), Vec3::NEG_X, 1.);
        spin(&mut map, 64 * 6);
        // They knocked, and neither ever stood in the other.
        assert!(map.spinners()[0].angle.abs() < 0.6 || map.spinners()[0].angle > 5.7);
        assert!(!boxes_meet(&map.0[1], &map.0[3]));
    }

    #[test]
    fn a_soldier_standing_on_a_carousel_deck_does_not_hold_it() {
        let mut map = Range::default();
        map.block("ground", vec3(0., -0.5, 0.), vec3(40., 1., 40.), 0);
        map.block("metal", vec3(0., 0.15, 0.), vec3(2.4, 0.3, 0.4), 0);
        map.add_spinner(&SpinnerData {
            node: "Carousel".into(),
            pivot: [0., 0.5, 0.],
            axis: [0., 1., 0.],
            reach: 1.3,
            length: 2.,
            solid: Some("metal".into()),
            inertia: 6.,
            friction: 0.25,
        });
        assert_eq!(map.spinners()[0].solids.len(), 1);
        // A shot at the deck's end turns it a little.
        map.strike_spinner(0, vec3(1.2, 0.15, 0.), Vec3::NEG_Z, 1.);
        let speed = map.spinners()[0].speed;
        assert!((0.3..1.).contains(&speed), "{speed}");
        let rider = [(vec3(0., 0.3, 0.), STAND_HEIGHT)];
        spin_with(&mut map, &rider, 64 * 4);
        let angle = map.spinners()[0].angle;
        assert!((0.2..1.2).contains(&angle), "{angle}");
        assert_eq!(map.spinners()[0].speed, 0.);
    }

    fn spin_with(map: &mut Range, bodies: &[(Vec3, f32)], ticks: usize) {
        for _ in 0..ticks {
            map.spin_spinners(bodies);
        }
    }
}
