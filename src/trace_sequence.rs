//! Optional input track for fixed-clock parade reviews.
//! The parade still drives locomotion, ground, appearance and death.
use super::{COMPILED, RECORDING_RATE, Shots, sample};
use crate::{
    client::muzzle_flash::MuzzleFlashes,
    injury::Figure,
    net::Pose,
    sim::{DT, Player, Range, RifleVariant, WeaponSlot},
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
    // Row 4.4. Single action, fixed camera, one real simulation clock.
    action: Option<Action>,
    // Select frag, begin charging, release.
    grenade: Option<[u32; 3]>,
    binoculars: Option<[u32; 2]>,
    flinch: Option<u32>,
    pitch: Vec<(u32, f32)>,
    head: Vec<(u32, f32)>,
    eyes: Vec<(u32, f32)>,
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Action {
    Reload,
    Magazine,
    Bolt,
    Throw,
}

// Offline parades have no scoreboard to supply the remote rifle label.
pub(in crate::client) fn parade_rifle() -> Option<&'static str> {
    (plan()?.action == Some(Action::Bolt)).then(|| RifleVariant::SniperBolt.specs().label)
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
    // Reconstruct from the start so querying a frame twice cannot fire twice.
    fn apply(&self, i: u32, pose: &mut Pose, map: &Range) -> bool {
        let aiming = |f| (self.aim[0]..self.aim[1]).contains(&f);
        pose.aiming = pose.alive() && aiming(i);
        if let Some(pitch) = angle(&self.pitch, i) {
            pose.pitch = pitch;
        }
        let [first, end] = self.fire;
        if self.action.is_none() && (first >= end || i < first) {
            return false;
        }
        let mut p = Player {
            feet: pose.feet,
            yaw: pose.yaw,
            height: pose.height,
            pitch: pose.pitch,
            ..default()
        };
        match self.action {
            Some(Action::Bolt) => p.select_rifle(RifleVariant::SniperBolt),
            Some(Action::Magazine) => p.ammo = 1,
            Some(Action::Throw) => p.frags = 1, // Last frag returns to rifle on release.
            _ => {}
        }
        let start = if self.action.is_some() { 0 } else { first };
        let mut next = 0;
        let mut fired = false;
        for frame in start..=i {
            // Assign every sim tick to exactly one recorded interval.
            let last = ((frame - start) as f32 / RECORDING_RATE / DT).round() as u32;
            p.ads = f32::from(aiming(frame));
            if let Some([on, off]) = self.binoculars {
                if frame == on {
                    p.switch_weapon(WeaponSlot::Binoculars);
                } else if frame == off {
                    p.switch_weapon(WeaponSlot::Rifle);
                }
            }
            if let Some([on, _, _]) = self.grenade
                && frame == on
            {
                p.switch_weapon(WeaponSlot::Frag);
            }
            while next <= last {
                if let Some([_, charge, release]) = self.grenade {
                    if (charge..release).contains(&frame) {
                        p.charge_throw(DT);
                    } else if frame == release && p.charge > 0. {
                        p.throw_frag(map).expect("recorded throw");
                    }
                }
                let shot = p.tick(
                    map,
                    (first..end).contains(&frame),
                    pose.alive() && self.reload == Some(frame),
                    DT,
                );
                fired |= frame == i && shot.is_some();
                next += 1;
            }
        }
        if self.action.is_some() {
            *pose = Pose::of(pose.id, &p).as_sent();
            return fired;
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
    let index = shots.recorded_frame()?;
    // The trigger cue is shared. Only a single actor can own a shot.
    assert!(
        poses.len() == 1 || plan.fire[0] >= plan.fire[1],
        "FC_PARADE_SEQUENCE fire requires one soldier"
    );
    let mut shot = false;
    for pose in &mut poses {
        shot |= plan.apply(index, pose, map);
    }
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
    fn remote_actions_sample_the_wire_and_trigger_only_at_the_recorded_edge() {
        use crate::net::HandAction;
        let map = Range::default();
        let sample = |spec: &str, i| {
            let plan: Plan = serde_json::from_str(spec).unwrap();
            let mut pose = Pose::of(1, &Player::default());
            let fired = plan.apply(i, &mut pose, &map);
            (fired, pose)
        };
        let bolt = r#"{"action":"bolt","fire":[10,11]}"#;
        assert!(sample(bolt, 10).0);
        let (shot, p) = sample(bolt, 23);
        assert!(!shot && matches!(p.action, HandAction::Bolt(t) if (0.3..0.4).contains(&t)));
        assert_eq!(sample(bolt, 48).1.action, HandAction::None);
        let toss = r#"{"action":"throw","grenade":[8,45,99]}"#;
        assert_eq!(sample(toss, 8).1.action, HandAction::Frag(0.));
        assert_eq!(sample(toss, 98).1.action, HandAction::Frag(1.));
        assert!(matches!(sample(toss, 99).1.action, HandAction::Throw(t) if t < 0.06));
        assert_eq!(sample(toss, 131).1.action, HandAction::None);
    }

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
