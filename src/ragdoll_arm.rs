//! Support on the sound elbow after a non-lethal arm strike.
use super::*;
use crate::{client::wounds::FlinchState, net::Pose};

#[derive(Default)]
pub(super) struct Support {
    seen: Option<f32>,
    hurt: Option<usize>,
    hp: u8,
    load: f32,
    planted: Option<Vec3>,
    offset: Vec3,
}

// A forearm can cross the centreline. Resolve the side from the
// segment at impact, before the next gait or weapon sample.
pub(super) fn struck_side(f: &Figure, region: Region, at: Vec3) -> usize {
    let distance = |i: usize| {
        let arm = |v| f.arms.transform_point(v);
        let (a, b) = match region {
            Region::UpperArm => (arm(f.shoulders[i]), arm(f.elbows[i])),
            Region::Forearm => (arm(f.elbows[i]), arm(f.hands[i])),
            Region::Thigh => (f.thighs[i].at.translation, f.shins[i].at.translation),
            Region::Shin => (f.shins[i].at.translation, f.shins[i].end()),
            _ => unreachable!(),
        };
        let d = b - a;
        at.distance_squared(a + d * ((at - a).dot(d) / d.length_squared().max(1e-6)).clamp(0., 1.))
    };
    usize::from(distance(1) < distance(0))
}

impl Support {
    // The wire carries no arm bits. Remember the side in the victim's
    // frame at impact, before the victim can turn or crawl past the point.
    fn observe(&mut self, p: &Pose, f: &Figure, hit: Option<&FlinchState>) {
        if p.hp > self.hp {
            self.hurt = None;
        }
        self.hp = p.hp;
        if let Some(hit) = hit
            && self.seen != Some(hit.last_trigger)
            && matches!(hit.region, Region::UpperArm | Region::Forearm)
        {
            self.seen = Some(hit.last_trigger);
            let at = Quat::from_rotation_y(-p.yaw) * (hit.point - p.feet);
            self.hurt = Some(struck_side(f, hit.region, at));
        }
    }

    fn apply(&mut self, f: &mut Figure, p: &Pose, dt: f32) {
        let target = self.hurt.map_or(0., |i| SIDES[i]);
        self.load += (target - self.load).clamp(-dt * 5., dt * 5.);
        if self.load == 0. || f.prone == 0. || f.hold.is_some() || f.climbing || p.rocket {
            self.planted = None;
            self.offset = Vec3::ZERO;
            return;
        }
        let good = usize::from(self.load < 0.);
        let ease = super::super::ease;
        // Let the knee take the load before shifting onto the sound elbow.
        let support = ease(self.load.abs())
            * ease((f.prone - 0.70) / 0.30)
            * ease((f.reload - 0.9) / 0.1)
            * (1. - ease((fc_server::rewind::rifle_pitch(f, p).abs() - 0.04) / 0.22));
        let velocity = Quat::from_rotation_y(-p.yaw) * p.speed.with_y(0.);
        let walk = injury::crawl_blend(1., velocity / 3.);
        let (along, lift) = injury::crawl_step(p.stride, SIDES[good], std::f32::consts::PI, 0.20);
        // Keep both hands on the weapon. Roll the shoulder line about
        // the loaded pad and pull the weapon and gloves through together.
        let pad = f.arms.transform_point(f.elbows[good]);
        // The support grip is higher than the trigger elbow at rest.
        let roll = if good == 1 { -0.055 } else { 0.12 };
        let turn = Quat::from_rotation_z(roll * support);
        // With two working legs the opposite knee already supplies the
        // pull. Keep its travel, including during recovery, so we don't
        // reach past the sling on every second half of the stroke.
        let mut shift = Vec3::Y * (0.081 + lift * walk * 0.025 - pad.y);
        if p.limp != injury::Limp::None {
            // The belt already travels over each planted knee. Subtract
            // that travel once so the elbow pulls at ground speed.
            let belt = (f.chest.translation - Vec3::X * p.lean * 0.24).with_y(0.);
            shift += velocity.normalize_or_zero() * along * walk - belt;
        }
        // The elbow pole still moves a little relative to the stock.
        // Lock the pad in world space only while loaded. Limit corrections
        // through a sharp turn or a missing snapshot and release on lift.
        if lift == 0. && walk >= 1. && support >= 0.99 {
            let yaw = Quat::from_rotation_y(p.yaw);
            let world = p.feet + yaw * (pad + shift);
            let anchor = *self.planted.get_or_insert(world);
            self.offset = (yaw.inverse() * (anchor - world))
                .with_y(0.)
                .clamp_length_max(0.022);
        } else {
            self.planted = None;
            self.offset *= (-26. * dt).exp();
        }
        shift += self.offset;
        f.arms.translation = pad + turn * (f.arms.translation - pad) + shift * support;
        f.arms.rotation = turn * f.arms.rotation;
    }
}

impl History {
    pub(in crate::client::kit) fn arm_support(
        &mut self,
        f: &mut Figure,
        p: &Pose,
        hit: Option<&FlinchState>,
        local: Option<&Health>,
        dt: f32,
    ) {
        fc_server::rewind::brace_rifle(f, p);
        if p.rocket {
            // The changing hand travels from the foregrip to the rear
            // of the tube. Let the clavicle follow the forward reach,
            // keeping the elbow outside the front of the plate. When
            // the case falls away, the empty hand stops at arm's length.
            let forward = ((f.hands[0].x + 0.19) / 0.37).clamp(0., 1.);
            f.shoulders[0] += vec3(0.026, 0., -0.058) * forward;
            let from = f.shoulders[0];
            // Unroll the palm as the arm reaches down for a fresh
            // case. A palm held upwards here would fold the wrist back.
            let low = super::super::ease((0.20 - f.hands[0].y) / 0.44);
            let dir = (f.hands[0] - from).normalize_or(Vec3::NEG_Y);
            let down = skeleton::hand_turn(-1., Vec3::X, dir);
            let wrist = f.hand_rotations()[0].slerp(down, low);
            f.rolls[0] = wrist * skeleton::grip_rotation(-1.).inverse();
            let to = skeleton::wrist(-1., f.hands[0], wrist) - from;
            let reach = to.clamp_length_max(skeleton::UPPER_ARM + skeleton::FOREARM - 0.003);
            f.hands[0] += reach - to;
            let pole = from + reach * 0.5 + vec3(-0.15, -0.14, -0.18 * forward);
            f.elbows[0] = skeleton::elbow(from, from + reach, pole);
        }
        if f.hold.is_some() {
            // As the rifle swings across the chest, make room for the
            // lifting sleeve alongside the plate. Keep the glove on its
            // barrel and the elbow on the same two-bone circle.
            let turn = f.chest.rotation.inverse() * f.arms.rotation;
            let load = super::super::ease((0.82 - (turn * Vec3::Z).z) / 0.56) * (1. - f.prone);
            let from = f.shoulders[1];
            let to = skeleton::wrist(1., f.hands[1], f.hand_rotations()[1]);
            let elbow = skeleton::elbow(from, to, f.elbows[1]);
            let at =
                f.chest.rotation.inverse() * (f.arms.transform_point(elbow) - f.chest.translation);
            let pole = elbow + turn.inverse() * Vec3::X * ((0.255 - at.x).clamp(0., 0.15) * load);
            f.elbows[1] = skeleton::elbow(from, to, pole);
        }
        let state = &mut self.support;
        if let Some(h) = local {
            let wounded = [false, true].map(|right| {
                h.wounds & (Region::UpperArm.bit(right) | Region::Forearm.bit(right)) != 0
            });
            state.hurt = match (h.arms, wounded) {
                (0, _) => None,
                (_, [true, false]) => Some(0),
                (_, [false, true]) => Some(1),
                _ => None,
            };
        } else {
            state.observe(p, f, hit);
        }
        state.apply(f, p, dt.max(0.));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{PRONE_HEIGHT, Player};

    fn prone() -> Pose {
        Pose::of(
            7,
            &Player {
                height: PRONE_HEIGHT,
                ..default()
            },
        )
    }

    #[test]
    fn remember_the_arm_at_impact_through_a_turn_until_treatment() {
        for hurt in [0, 1] {
            for region in [Region::UpperArm, Region::Forearm] {
                let mut p = prone();
                p.hp = 62;
                p.yaw = -1.24;
                p.feet = vec3(3., 1., -8.);
                let f = fc_server::rewind::body(&p).figure;
                let local = f.arms.transform_point(f.elbows[hurt]);
                let mut hit = FlinchState {
                    region,
                    elapsed: 0.,
                    last_trigger: 3.,
                    point: p.feet + Quat::from_rotation_y(p.yaw) * local,
                    dir: Vec3::Z,
                };
                let mut support = Support::default();
                support.observe(&p, &f, Some(&hit));
                assert_eq!(support.hurt, Some(hurt));
                p.yaw += 2.8;
                p.feet.z += 3.;
                support.observe(&p, &f, Some(&hit));
                assert_eq!(support.hurt, Some(hurt));
                hit.region = Region::Chest;
                hit.last_trigger += 1.;
                support.observe(&p, &f, Some(&hit));
                assert_eq!(support.hurt, Some(hurt));
                p.hp = 100;
                support.observe(&p, &f, Some(&hit));
                assert_eq!(support.hurt, None);
            }
        }
    }

    #[test]
    fn local_arm_wounds_transfer_the_load_and_release_after_treatment() {
        for hurt in [0, 1] {
            let p = prone();
            let original = fc_server::rewind::body(&p).figure;
            let mut f = original;
            let mut health = Health {
                arms: 1,
                hp: 75,
                wounds: Region::Forearm.bit(hurt == 1),
                ..default()
            };
            let mut history = History::default();
            history.arm_support(&mut f, &p, None, Some(&health), 0.25);
            let pad = |i: usize| f.arms.transform_point(f.elbows[i]);
            assert!((pad(1 - hurt).y - 0.081).abs() < 0.001);
            assert!(pad(hurt).y > pad(1 - hurt).y + 0.02);
            assert_eq!(original.hands, f.hands);
            assert!(health.treat());
            let mut f = original;
            history.arm_support(&mut f, &p, None, Some(&health), 0.25);
            assert_eq!(original.arms, f.arms);
        }
    }

    #[test]
    fn one_arm_pulls_at_ground_speed_without_counting_belt_travel_twice() {
        for hurt in [0, 1] {
            let good = 1 - hurt;
            for dir in [Vec3::NEG_Z, Vec3::Z, Vec3::X, Vec3::NEG_X] {
                let mut p = prone();
                p.speed = dir * 0.55;
                let mut support = Support {
                    hurt: Some(hurt),
                    ..default()
                };
                let mut last: Option<Vec3> = None;
                // Eight samples inside the contralateral elbow stance.
                for k in 0..8 {
                    let phase = if good == 1 { 0. } else { 0.5 } + k as f32 * 0.025;
                    p.stride = phase * std::f32::consts::TAU / 3.;
                    p.feet = dir * p.stride / 4.8;
                    let mut f = fc_server::rewind::body(&p).figure;
                    kit::AimSpring::default().pose_with(&mut f, 0., Some((0.618, 0.55)));
                    support.apply(&mut f, &p, 0.25);
                    let pad = |i: usize| p.feet + f.arms.transform_point(f.elbows[i]);
                    assert!(pad(hurt).y > pad(good).y + 0.02);
                    if let Some(previous) = last {
                        let slip = pad(good).distance(previous);
                        assert!(slip < 0.0001, "arm {hurt} {dir} slipped {slip}");
                    }
                    last = Some(pad(good));
                }
            }
        }
    }

    #[test]
    fn a_slung_rifle_does_not_drag_the_throwing_hand_to_the_floor() {
        let mut p = prone();
        p.height = 1.25 - 0.57 * 0.59;
        for charge in [0., 0.5, 1.] {
            let action = kit::Handling {
                item: kit::Item::Grenade,
                draw: 1.,
                charge,
                ..default()
            };
            let mut f = action.pose(
                &p,
                fc_sim::character_profile::standard().gait,
                &kit::AimSpring::default(),
                0.,
                None,
            );
            let held = f.drivers().held;
            History::default().arm_support(&mut f, &p, None, None, 1. / 60.);
            assert_eq!(f.drivers().held, held);
        }
    }

    #[test]
    fn a_second_arm_hit_cannot_break_the_supported_rifle_carry() {
        let gait = fc_sim::character_profile::standard().gait;
        let mut history = History::default();
        for k in 0..=24 {
            let t = 0.56 + k as f32 * 0.0025;
            let mut p = prone();
            p.height = 1.25 - 0.57 * t;
            let mut f = fc_server::rewind::body_with_gait(&p, 0., gait).figure;
            let planted = fc_server::rewind::body(&p).figure;
            let i = usize::from(k >= 12);
            let hit = FlinchState {
                region: Region::UpperArm,
                point: planted.arms.transform_point(planted.elbows[i]),
                dir: Vec3::Z,
                elapsed: (k % 12) as f32 / 60.,
                last_trigger: i as f32 * 0.2,
            };
            history.arm_support(&mut f, &p, Some(&hit), None, 1. / 60.);
            history.react(&hit, &Transform::IDENTITY, &mut f, 0., 1. / 60.);
            assert!(f.arms.translation.distance(planted.arms.translation) < 1e-5);
            assert!(f.arms.rotation.angle_between(planted.arms.rotation) < 0.002);
            assert_eq!(f.hands, planted.hands);
            for j in [0, 1] {
                assert_eq!(f.shins[j].at.translation, planted.shins[j].at.translation);
            }
        }
    }
}
