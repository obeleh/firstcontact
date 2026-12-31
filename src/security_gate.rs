//! Anti-theft gates in shop doorways: they beep and flash for a few seconds
//! when somebody walks through.
//!
//! Every client watches the players it draws, so nothing goes over the
//! network. The beeps are separate sounds, so they keep coming from the gate
//! while the listener turns or walks away.

use super::{Controls, Sound, kit};
use crate::sim::maps::SecurityGateData;
use crate::sim::{Player, Range};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use std::collections::HashMap;

pub(super) const BEEP: &str = "gate-alarm.ogg";
/// How long an alarm lasts, in seconds, and how many beeps fill it.
const LASTS: f32 = 4.;
const BEEPS: u32 = 8;
/// A longer step than this between two frames is a respawn, not a walk.
const LONGEST_STEP: f32 = 2.;
/// Past this distance the beeps are lost in the street.
const HEARD: f32 = 60.;

/// The red lamps on the posts of one gate.
#[derive(Component)]
pub(super) struct Lamps(usize);

/// Whether somebody who moved from `from` to `to` passed between the posts.
fn passed(gate: &SecurityGateData, from: Vec3, to: Vec3) -> bool {
    let home = Quat::from_rotation_y(-gate.yaw);
    let local = |p: Vec3| home * (p - Vec3::from_array(gate.pos));
    let (a, b) = (local(from), local(to));
    if (a.z < 0.) == (b.z < 0.) || from.distance(to) > LONGEST_STEP {
        return false;
    }
    let at = a.lerp(b, a.z / (a.z - b.z));
    at.x.abs() < gate.width / 2. && (-0.5..1.5).contains(&at.y)
}

/// One gate's alarm.
#[derive(Default, Clone, Copy)]
pub(super) struct Alarm {
    began: Option<f32>,
    beeped: u32,
}

impl Alarm {
    /// Starts at `now`, unless it is still sounding.
    fn trip(&mut self, now: f32) {
        if self.began.is_none() {
            *self = Self {
                began: Some(now),
                beeped: 0,
            };
        }
    }

    /// Whether a beep is due, and whether the lamps are lit.
    fn step(&mut self, now: f32) -> (bool, bool) {
        let Some(began) = self.began else {
            return (false, false);
        };
        let beat = (now - began).max(0.) / LASTS * BEEPS as f32;
        if beat >= BEEPS as f32 {
            self.began = None;
            return (false, false);
        }
        let due = beat as u32 >= self.beeped;
        if due {
            self.beeped = beat as u32 + 1;
        }
        (due, beat.fract() < 0.55)
    }
}

/// Spawns the gate's lamps, dark until somebody passes. The posts
/// themselves belong to the shop's model.
pub(super) fn spawn(
    commands: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    index: usize,
    gate: &SecurityGateData,
) {
    let mesh = meshes.add(Cuboid::new(0.045, 0.03, 0.26));
    let red = materials.add(StandardMaterial {
        base_color: Color::srgb(1., 0.08, 0.05),
        emissive: LinearRgba::rgb(14., 0.35, 0.2),
        ..default()
    });
    let turn = Quat::from_rotation_y(gate.yaw);
    for side in [-1., 1.] {
        let at = Vec3::from_array(gate.pos) + turn * vec3(side * gate.width / 2., 1.575, 0.);
        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(red.clone()),
            Transform::from_translation(at).with_rotation(turn),
            Visibility::Hidden,
            NotShadowCaster,
            Lamps(index),
        ));
    }
}

/// Trips an alarm when a player walks through a gate, then sounds and
/// flashes it.
pub(super) fn watch(
    map: Res<Range>,
    player: Res<Player>,
    mut controls: ResMut<Controls>,
    others: Query<(&kit::Remote, &GlobalTransform)>,
    mut lamps: Query<(&Lamps, &mut Visibility)>,
    mut seen: Local<HashMap<Option<u64>, Vec3>>,
    mut alarms: Local<Vec<Alarm>>,
) {
    let gates = &map.5.security_gates;
    if gates.is_empty() {
        seen.clear();
        alarms.clear();
        return;
    }
    alarms.resize(gates.len(), Alarm::default());
    let now = controls.elapsed;
    let bodies: HashMap<_, _> = others
        .iter()
        .filter(|(remote, _)| remote.alive())
        .map(|(remote, at)| (Some(remote.id()), at.translation()))
        .chain([(None, player.feet)])
        .collect();
    for (id, &to) in &bodies {
        let Some(&from) = seen.get(id) else {
            continue;
        };
        for (gate, alarm) in gates.iter().zip(alarms.iter_mut()) {
            if passed(gate, from, to) {
                alarm.trip(now);
            }
        }
    }
    *seen = bodies;
    let mut lit = vec![false; gates.len()];
    for (i, (gate, alarm)) in gates.iter().zip(alarms.iter_mut()).enumerate() {
        let (due, on) = alarm.step(now);
        lit[i] = on;
        let source = Vec3::from_array(gate.pos) + Vec3::Y * 1.4;
        let distance = source.distance(player.eye());
        if due && distance < HEARD {
            let mut beep = Sound::distant(BEEP, now, distance, 0.5 / (1. + distance / 7.));
            beep.source = Some(source);
            controls.sounds.push(beep);
        }
    }
    for (Lamps(i), mut visible) in &mut lamps {
        visible.set_if_neq(if lit.get(*i) == Some(&true) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GATE: SecurityGateData = SecurityGateData {
        pos: [10., 0., 5.],
        yaw: std::f32::consts::FRAC_PI_2,
        width: 2.2,
    };

    #[test]
    fn only_a_walk_between_the_posts_trips_a_gate() {
        let (out, inside) = (vec3(10.1, 0., 5.4), vec3(9.9, 0., 5.3));
        assert!(passed(&GATE, out, inside) && passed(&GATE, inside, out));
        assert!(!passed(&GATE, out, out + Vec3::Z * 0.2));
        // Past the end of the gate, over the roof, and a respawn.
        let aside = Vec3::Z * 1.5;
        assert!(!passed(&GATE, out + aside, inside + aside));
        assert!(!passed(&GATE, out + Vec3::Y * 8., inside + Vec3::Y * 8.));
        assert!(!passed(&GATE, out, vec3(-20., 0., 5.)));
    }

    #[test]
    fn an_alarm_beeps_eight_times_over_four_seconds() {
        for frame in [1. / 144., 1. / 30.] {
            let mut alarm = Alarm::default();
            assert_eq!(alarm.step(3.), (false, false));
            alarm.trip(10.);
            let (mut beeps, mut last, mut now) = (0, 0., 10.);
            while now < 18. {
                // Walking back through does not start it over.
                if now < 12. {
                    alarm.trip(now);
                }
                let (due, on) = alarm.step(now);
                beeps += due as u32;
                if on {
                    last = now;
                }
                now += frame;
            }
            assert_eq!(beeps, BEEPS);
            assert!((13.5..14.).contains(&last), "{last}");
            alarm.trip(20.);
            assert!(alarm.step(20.).0);
        }
    }
}
