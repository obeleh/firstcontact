//! Optional, single-actor input track for fixed-clock parade reviews.
//! The parade still drives locomotion, ground, appearance and death.
use super::{COMPILED, RECORDING_RATE, Shots, sample};
use crate::{
    client::muzzle_flash::MuzzleFlashes,
    injury::Figure,
    net::Pose,
    sim::{DT, Player, Range, WeaponSlot},
};
use bevy::prelude::*;
use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Plan {
    // Half-open intervals in recorded frames. Angles in degrees.
    aim: [u32; 2],
    fire: [u32; 2],
    reload: Option<u32>,
    binoculars: Option<[u32; 2]>,
    flinch: Option<u32>,
    pitch: Vec<(u32, f32)>,
    head: Vec<(u32, f32)>,
    eyes: Vec<(u32, f32)>,
}

static PLAN: OnceLock<Plan> = OnceLock::new();

pub(super) fn install() {
    if let Ok(spec) = std::env::var("FC_PARADE_SEQUENCE") {
        let plan = serde_json::from_str(&spec).expect("FC_PARADE_SEQUENCE JSON");
        assert!(PLAN.set(plan).is_ok());
    }
}

#[inline]
fn plan() -> Option<&'static Plan> {
    if COMPILED { PLAN.get() } else { None }
}

#[derive(Default)]
pub(super) struct Cue {
    index: u32,
    pub(super) shot: bool,
}

fn angle(keys: &[(u32, f32)], i: u32) -> Option<f32> {
    let n = keys.partition_point(|&(frame, _)| frame <= i);
    let &(a, start) = keys.get(n.checked_sub(1)?)?;
    let Some(&(b, end)) = keys.get(n) else {
        return (a == i).then(|| start.to_radians());
    };
    let t = (i - a) as f32 / (b - a) as f32;
    Some((start + (end - start) * t * t * (3. - 2. * t)).to_radians())
}

impl Plan {
    // Reconstruct from the trigger edge so querying a frame twice cannot
    // fire twice. All shooting here is stationary under settled sights.
    fn apply(&self, i: u32, pose: &mut Pose, map: &Range) -> bool {
        let aiming = |f| (self.aim[0]..self.aim[1]).contains(&f);
        pose.aiming = pose.alive() && aiming(i);
        if let Some(pitch) = angle(&self.pitch, i) {
            pose.pitch = pitch;
        }
        let [first, end] = self.fire;
        if first >= end || i < first {
            return false;
        }
        let mut p = Player {
            feet: pose.feet,
            yaw: pose.yaw,
            height: pose.height,
            pitch: pose.pitch,
            ..default()
        };
        let mut next = 0;
        let mut fired = false;
        for frame in first..=i {
            // Assign every sim tick to exactly one recorded interval.
            let last = ((frame - first) as f32 / RECORDING_RATE / DT).round() as u32;
            p.ads = f32::from(aiming(frame));
            if let Some([on, off]) = self.binoculars {
                if frame == on {
                    p.switch_weapon(WeaponSlot::Binoculars);
                } else if frame == off {
                    p.switch_weapon(WeaponSlot::Rifle);
                }
            }
            while next <= last {
                let shot = p.tick(
                    map,
                    frame < end,
                    pose.alive() && self.reload == Some(frame),
                    DT,
                );
                fired |= frame == i && shot.is_some();
                next += 1;
            }
        }
        pose.glasses = p.slot == WeaponSlot::Binoculars;
        pose.ammo = p.ammo;
        pose.recoil = p.recoil.hypot(p.kick);
        pose.pitch = p.pitch;
        pose.yaw = p.yaw;
        pose.reload = if pose.alive() { p.reload.max(0.) } else { 0. };
        pose.alive() && fired
    }
}

#[inline]
pub(in crate::client) fn parade(shots: &Shots, map: &Range) -> Option<Vec<Pose>> {
    let Some(plan) = plan() else {
        return shots.parade_on(map);
    };
    let mut poses = shots.parade_on(map)?;
    let [pose] = poses.as_mut_slice() else {
        panic!("FC_PARADE_SEQUENCE requires one soldier");
    };
    let index = shots.recorded_frame()?;
    let shot = plan.apply(index, pose, map);
    sample(|s| s.cue = Cue { index, shot });
    Some(poses)
}

// A timed wound enters once. WoundQueue advances it from then on.
// Without a timed key, retain the original held-peak parade.
#[inline]
pub(in crate::client) fn flinch_elapsed(shots: &Shots, held: f32) -> Option<f32> {
    match plan().and_then(|p| p.flinch) {
        Some(i) => (shots.recorded_frame() == Some(i)).then_some(0.),
        None => Some(held),
    }
}

#[inline]
pub(in crate::client) fn action(id: u64, figure: &mut Figure, flashes: &mut MuzzleFlashes) {
    if let Some(plan) = plan() {
        sample(|s| {
            // Hand the last key back to the live turn lead instead of
            // snapping from the scripted value to a moving target.
            let i = s.cue.index;
            if let Some(yaw) = angle(&plan.head, i) {
                let left = plan.head.last().unwrap().0 - i;
                figure.glance = figure.glance.lerp(yaw, (left as f32 / 8.).min(1.));
            }
            if s.cue.shot {
                flashes.trigger_remote(id);
            }
        });
    }
    sample(|s| {
        s.before_hit.insert(id, *figure);
    });
}

#[inline]
pub(in crate::client) fn gaze() -> Option<Vec2> {
    let plan = plan()?;
    let mut gaze = None;
    sample(|s| gaze = angle(&plan.eyes, s.cue.index).map(|yaw| vec2(-yaw, 0.)));
    gaze
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_round_triggers_once_and_reload_is_interrupted() {
        let map = Range::default();
        let plan = Plan {
            aim: [2, 41],
            fire: [15, 36],
            reload: Some(53),
            ..default()
        };
        let mut ammo = Player::default().ammo;
        let mut shots = 0;
        for i in 0..80 {
            let mut pose = Pose::of(1, &Player::default());
            pose.hp = if i < 70 { 100 } else { 0 };
            let fired = plan.apply(i, &mut pose, &map);
            if i >= 70 {
                assert!(!fired && pose.reload == 0.);
                continue;
            }
            assert_eq!(ammo - pose.ammo, u8::from(fired));
            assert_eq!(pose.reload > 0., i >= 53);
            assert_eq!(pose.aiming, (2..41).contains(&i));
            ammo = pose.ammo;
            shots += u8::from(fired);
        }
        assert!(shots > 5);
    }

    #[test]
    fn optical_switch_cancels_the_magazine_transfer() {
        let map = Range::default();
        let plan = Plan {
            pitch: vec![(3, 0.), (6, 55.), (10, 0.)],
            fire: [15, 16],
            reload: Some(33),
            binoculars: Some([50, 72]),
            ..default()
        };
        let sample = |i| {
            let mut pose = Pose::of(1, &Player::default());
            plan.apply(i, &mut pose, &map);
            pose
        };
        assert_eq!(sample(6).pitch, 55f32.to_radians());
        assert!(sample(49).reload > 0.);
        assert!(sample(50).glasses && sample(50).reload == 0.);
        assert!(!sample(72).glasses);
        assert_eq!(sample(90).ammo, sample(49).ammo);
    }

    #[test]
    fn attention_keys_release_the_idle_driver() {
        let keys = [(9, 0.), (15, 16.), (21, 0.)];
        assert_eq!(angle(&keys, 8), None);
        assert_eq!(angle(&keys, 12), Some(8f32.to_radians()));
        assert_eq!(angle(&keys, 15), Some(16f32.to_radians()));
        assert_eq!(angle(&keys, 22), None);
    }
}
