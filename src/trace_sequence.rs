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
    Pistol,
    Rocket,
    Sopmod,
}

impl Plan {
    fn weapon(&self) -> Option<RifleVariant> {
        match self.action {
            Some(Action::Pistol) => Some(RifleVariant::Pistol),
            Some(Action::Bolt) => Some(RifleVariant::SniperBolt),
            Some(Action::Sopmod) => Some(RifleVariant::Suppressed),
            _ => None,
        }
    }
}

// Offline parades have no scoreboard to supply the remote rifle label.
pub(in crate::client) fn parade_rifle() -> Option<&'static str> {
    Some(plan()?.weapon()?.specs().label)
}

static PLAN: OnceLock<Plan> = OnceLock::new();

pub(super) fn install(app: &mut App) {
    if let Ok(spec) = std::env::var("FC_PARADE_SEQUENCE") {
        let plan: Plan = serde_json::from_str(&spec).expect("FC_PARADE_SEQUENCE JSON");
        let rocket = plan.action == Some(Action::Rocket);
        assert!(PLAN.set(plan).is_ok());
        if rocket {
            app.add_systems(
                Update,
                launch
                    .after(crate::client::kit::remotes)
                    .before(crate::client::rocket_launcher::fly),
            );
        }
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
    launch: Option<crate::net::GrenadeCue>,
}

// Feed the simulated launch to the same renderer as a remote network cue.
fn launch(mut controls: ResMut<crate::client::Controls>) {
    sample(|s| {
        if let Some(cue) = s.cue.launch.take() {
            controls.rocket_cues.push(cue);
        }
    });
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
    fn apply(&self, i: u32, pose: &mut Pose, map: &Range) -> Cue {
        let mut cue = Cue {
            index: i,
            ..default()
        };
        let aiming = |f| (self.aim[0]..self.aim[1]).contains(&f);
        pose.aiming = pose.alive() && aiming(i);
        if let Some(pitch) = angle(&self.pitch, i) {
            pose.pitch = pitch;
        }
        let [first, end] = self.fire;
        if self.action.is_none() && (first >= end || i < first) {
            return cue;
        }
        let mut p = Player {
            feet: pose.feet,
            yaw: pose.yaw,
            height: pose.height,
            pitch: pose.pitch,
            ..default()
        };
        match self.action {
            Some(Action::Pistol) => {
                p.switch_weapon(WeaponSlot::Pistol);
                p.equip = 0.;
            }
            Some(Action::Rocket) => {
                p.select_kit(crate::sim::UnitRole::Grenadier, RifleVariant::Carbine)
                    .unwrap();
                p.switch_weapon(WeaponSlot::Rocket);
                p.equip = 0.;
            }
            Some(Action::Sopmod | Action::Bolt) => p.select_rifle(self.weapon().unwrap()),
            Some(Action::Magazine) => p.ammo = 1,
            Some(Action::Throw) => p.frags = 1, // Last frag returns to rifle on release.
            _ => {}
        }
        let start = if self.action.is_some() { 0 } else { first };
        let mut next = 0;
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
                // One recorded frame spans multiple sim ticks. Release
                // after launch so a second press on the empty tube
                // does not start a reload in the same frame.
                let fire = (first..end).contains(&frame)
                    && (p.slot != WeaponSlot::Rocket || p.rocket_loaded);
                let shot = p.tick(map, fire, pose.alive() && self.reload == Some(frame), DT);
                cue.shot |= frame == i && shot.is_some();
                if fire
                    && p.slot == WeaponSlot::Rocket
                    && let Some(launch) = p.fire_rocket()
                    && frame == i
                {
                    cue.shot = true;
                    cue.launch = Some(crate::net::GrenadeCue::Rocket {
                        owner: pose.id,
                        launch,
                    });
                }
                next += 1;
            }
        }
        if self.action.is_some() {
            *pose = Pose::of(pose.id, &p).as_sent();
            return cue;
        }
        pose.glasses = p.slot == WeaponSlot::Binoculars;
        pose.ammo = p.ammo;
        pose.recoil = p.recoil.hypot(p.kick);
        pose.pitch = p.pitch;
        pose.yaw = p.yaw;
        pose.reload = if pose.alive() { p.reload.max(0.) } else { 0. };
        cue.shot &= pose.alive();
        cue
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
    let mut cue = Cue { index, ..default() };
    for pose in &mut poses {
        cue = plan.apply(index, pose, map);
    }
    sample(|s| s.cue = cue);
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
            if s.cue.shot && plan.action != Some(Action::Rocket) {
                flashes.trigger_remote(id, plan.weapon().unwrap_or_default());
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
            let fired = plan.apply(i, &mut pose, &map).shot;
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
    fn new_weapons_fire_once_and_keep_their_slot_across_the_wire() {
        let map = Range::default();
        for (action, rounds) in [
            (Action::Pistol, 17),
            (Action::Rocket, 1),
            (Action::Sopmod, 30),
        ] {
            let plan = Plan {
                action: Some(action),
                aim: [2, 20],
                fire: [10, 11],
                ..default()
            };
            for i in [0, 9, 10, 11] {
                let mut pose = Pose::of(1, &Player::default());
                let cue = plan.apply(i, &mut pose, &map);
                assert_eq!(cue.shot, i == 10);
                assert_eq!(cue.launch.is_some(), i == 10 && action == Action::Rocket);
                assert_eq!(pose.aiming, i >= 2);
                assert_eq!(pose.pistol, action == Action::Pistol);
                assert_eq!(pose.rocket, action == Action::Rocket);
                assert_eq!(pose.reload, 0.);
                assert_eq!(pose.action, crate::net::HandAction::None);
                assert_eq!(pose.ammo, rounds - u8::from(i >= 10));
            }
        }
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
            let fired = plan.apply(i, &mut pose, &map).shot;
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
