//! Death physics and non-lethal stagger for drawn soldiers.
#[path = "ragdoll.rs"]
mod ragdoll;
pub use ragdoll::{Collapse, collapsed_rig};
pub(super) use ragdoll::{
    History, SLING, arm_capsules, chest_capsules, dressed, fingers, launchers,
};

#[path = "kit_joint_limits.rs"]
pub(super) mod limits;

use crate::client::wounds::PendingWound;
use crate::injury::{Figure, Limb, Region};
#[cfg(test)]
use crate::{
    injury::{Rig, shoulder},
    sim::STAND_HEIGHT,
};
use bevy::prelude::*;

impl Collapse {
    pub(in crate::client) fn local(
        p: &crate::sim::Player,
        link: Option<&crate::net::Client>,
    ) -> Self {
        let fatal = link.and_then(|l| recorded_hit(&l.recording, l.id, l.snapshot_tick()));
        // Local prediction and remote interpolation need not agree on the
        // low bits of feet.x. The victim ID is stable on both clients.
        let seed = link.map_or(0, |l| l.id);
        Self::from_hit(fatal, p.health.last, p.feet, p.speed, p.yaw, seed)
            .with_stance(p.height)
            .with_stride(p.stride)
    }

    pub(super) fn from_hit(
        hit: Option<PendingWound>,
        fallback: Option<Region>,
        feet: Vec3,
        speed: Vec3,
        yaw: f32,
        seed: u64,
    ) -> Self {
        let c = Self::with_impact(
            hit.map(|h| h.region).or(fallback),
            hit.map(|h| h.shot_dir),
            speed,
            yaw,
            seed,
        );
        match hit {
            Some(h) => c.at_point(h.world_point, feet, yaw),
            None => c,
        }
    }
}

// The live inventory systems run in Update and clear binoculars on death.
// Keep the sampled prop on the drawing rig, including replay and shadow.
// Keep the upright remote rifle on its sling. Prone and local optics
// replace the rifle and its independently mounted magazine.
pub(super) fn show_prop(
    mut parts: Query<(&super::ArmJoint, &ChildOf, &mut Visibility)>,
    parents: Query<&ChildOf, With<super::Joint>>,
    soldiers: Query<(Option<&super::Remote>, Option<&super::LocalShadowBody>)>,
) {
    use super::ArmJoint::*;
    for (part, parent, mut visible) in &mut parts {
        if !matches!(part, Rifle | Magazine | Binoculars) {
            continue;
        }
        let Ok(body) = parents.get(parent.parent()) else {
            continue;
        };
        let Ok((remote, shadow)) = soldiers.get(body.parent()) else {
            continue;
        };
        let fall = remote
            .and_then(|r| r.collapse.as_ref())
            .or_else(|| shadow.and_then(|s| s.collapse.as_ref()));
        let optics = fall.is_some_and(Collapse::has_optics);
        let launcher = fall.is_some_and(Collapse::has_launcher);
        let hidden =
            launcher || (optics && (shadow.is_some() || fall.and_then(Collapse::stowed).is_none()));
        // Only this system hides the mount. The inventory systems
        // restore the pair and magazines on respawn.
        if hidden || (optics && matches!(part, Binoculars)) || matches!(part, Rifle) {
            visible.set_if_neq(if launcher || (hidden && !matches!(part, Binoculars)) {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            });
        }
    }
}

// Local shots against us bypass the opponent decal queue. The client
// records landed events with the receiving snapshot's tick.
pub(super) fn recorded_hit(
    recording: &crate::playback::Recording,
    id: u64,
    shown: u64,
) -> Option<PendingWound> {
    let tick = recording.death(id).filter(|&t| t <= shown)?;
    recording
        .events(tick.saturating_sub(1), tick)
        .find_map(|e| {
            let strike = e.shot.strike?;
            (e.landed && e.victim == Some(id) && strike.remaining == 0).then(|| PendingWound {
                victim: e.victim,
                region: strike.region,
                world_point: e.shot.end,
                shot_dir: (e.shot.end - e.shot.muzzle).normalize_or_zero(),
                damage: strike.damage.max(strike.region.damage()),
            })
        })
}

// Offline target strikes have no network victim ID. Assign each strike
// once, to the nearest station, just as for marks on the dummy.
pub(super) fn dummy_hit(
    map: &crate::sim::Range,
    index: usize,
    hits: &[PendingWound],
) -> Option<PendingWound> {
    hits.iter().copied().find(|h| {
        let distance = |pos| {
            crate::injury::station(pos)
                .translation
                .distance_squared(h.world_point)
        };
        map.5
            .stations
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| distance(**a).total_cmp(&distance(**b)))
            .is_some_and(|(i, pos)| i == index && distance(*pos) < 2.2 * 2.2)
    })
}

/// `FC_PARADE_FALL=<region>,<degrees>[,left|right|high]`: the region and the side a parade
/// soldier's fatal bullet comes from, in degrees left of the way they face
/// (0 from the front, 180 from behind, 90 from their left), for pictures of
/// directional deaths. Optionally aim at a live capsule for impact checks.
fn parade_fall(yaw: f32) -> Option<(Region, Vec3, Option<usize>)> {
    let spec = std::env::var("FC_PARADE_FALL").ok()?;
    let mut parts = spec.split(',');
    let region = match parts.next()?.trim() {
        "head" => Region::Head,
        "arm" => Region::UpperArm,
        "leg" => Region::Thigh,
        "gut" => Region::Abdomen,
        _ => Region::Chest,
    };
    let from: f32 = parts
        .next()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0.);
    let towards = Quat::from_rotation_y(yaw + from.to_radians()) * Vec3::Z;
    let limb = match parts.next() {
        Some("left" | "high") => Some(0),
        Some("right") => Some(1),
        _ => None,
    };
    Some((region, towards, limb))
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// How far a standing soldier's stagger step reaches when a full-weight
/// bullet knocks the body off balance.
const STAGGER_STEP: f32 = 0.2;
/// How far, in radians, a full-weight hit tips the trunk over the hips
/// from upright, the flinch's own lean included: a hit from the front or
/// behind, then one from the side, which the spine gives to further.
const STAGGER_TILT: [f32; 2] = [0.19, 0.225];
/// How far, in radians, the head tips back past the trunk on a hit from
/// the front.
const STAGGER_HEAD: f32 = 0.14;

/// A non-lethal hit pushes the body the way the bullet travelled. The
/// weight goes over the struck side and that foot takes a quick step to
/// catch it, then the soldier steps back into place, all inside the flinch.
/// It runs on top of [`FlinchState::apply`]'s turn of the upper body. Leg
/// hits buckle the knee instead, and a soldier lying down has nothing to
/// step with. Only the drawn pose moves; the hit volumes do not.
///
/// [`FlinchState::apply`]: crate::client::wounds::FlinchState::apply
pub(in crate::client) fn stagger(
    flinch: &crate::client::wounds::FlinchState,
    root: &Transform,
    f: &mut Figure,
) {
    use crate::client::wounds::FLINCH_DURATION;
    // A knee already taking weight cannot take a second catch step.
    let upright = ease((f.chest.translation.y - 0.66) / 0.14);
    let weight = match flinch.region {
        Region::Thigh | Region::Shin => return,
        Region::Head => 0.5,
        Region::UpperArm | Region::Forearm => 0.6,
        Region::Chest | Region::Abdomen | Region::Pelvis => 1.,
    } * upright;
    let u = flinch.elapsed / FLINCH_DURATION;
    let inverse = root.rotation.inverse();
    let push = (inverse * flinch.dir).with_y(0.).normalize_or_zero();
    if weight <= 0. || !(0. ..1.).contains(&u) || push == Vec3::ZERO {
        return;
    }
    let struck = inverse * (flinch.point - root.translation) - f.chest.translation;
    // Sideways the foot on the side the body goes steps; otherwise the
    // struck side's foot, whose shoulder the bullet turned.
    let i = if push.x.abs() > 0.5 {
        usize::from(push.x > 0.)
    } else {
        usize::from(struck.x >= 0.)
    };
    // Out over the first third of the flinch, about 0.15 s, and back over
    // its last.
    let (out, back) = ((u - 0.04) / 0.36, (u - 0.58) / 0.42);
    let step = ease(out) * (1. - ease(back));
    let arc = |t: f32| (std::f32::consts::PI * t.clamp(0., 1.)).sin();
    let lift = 0.045 * arc(out).max(arc(back)) * weight;
    let reach = STAGGER_STEP * weight * step;
    // The hips ride over towards the new base and sink into the catch.
    let shift = push * (0.04 * weight * step + 0.35 * reach) - Vec3::Y * 0.025 * weight * step;
    f.chest.translation += shift;
    f.arms.translation += shift;
    // The bullet moves the shoulders before the feet can: the trunk tips
    // over the hips the way it went at the jolt and stays there through the
    // step, so the sternum trails a hit from the front and a hit from the
    // side rolls the shoulder line away from it. Top up the flinch's lean.
    let mut flinched = *f;
    flinch.apply(root, &mut flinched);
    let lean =
        (flinched.chest.rotation * f.chest.rotation.inverse() * Vec3::Y).angle_between(Vec3::Y);
    let hold = ease(u / 0.18) * (1. - ease(back));
    // A ready stance leans into the rifle. Knocked back, the trunk first
    // undoes that lean, so the tilt is measured from the vertical and the
    // shoulders end up behind the belt rather than over it.
    let up = f.chest.rotation * Vec3::Y;
    let stood = up.dot(push).atan2(up.y) - lean;
    let tilt =
        (STAGGER_TILT[0].lerp(STAGGER_TILT[1], push.x.abs()) + (-stood).max(0.)) * weight * hold;
    let bend = Quat::from_axis_angle(Vec3::Y.cross(push).normalize(), (tilt - lean).max(0.));
    // The head trails the trunk going back, chin up.
    f.look += STAGGER_HEAD * push.z.max(0.) * weight * hold;
    let pelvis = f.chest.translation;
    f.chest.rotation = bend * f.chest.rotation;
    f.arms.translation = pelvis + bend * (f.arms.translation - pelvis);
    f.arms.rotation = bend * f.arms.rotation;
    for leg in 0..2 {
        let hip = f.thighs[leg].at.translation + shift;
        let mut ankle = f.shins[leg].end();
        if leg == i {
            ankle += push * reach + Vec3::Y * lift;
        }
        let (upper, lower) = (f.thighs[leg].length, f.shins[leg].length);
        let ankle = hip + (ankle - hip).clamp_length_max(upper + lower - 0.01);
        let knee = crate::injury::knee(hip, ankle, upper, Vec3::NEG_Z);
        f.thighs[leg] = Limb::between(hip, knee);
        f.shins[leg] = Limb::between(knee, ankle);
    }
}

#[cfg(test)]
pub(in crate::client) mod tests {
    use super::*;
    #[test]
    fn confirmed_fatal_hits_survive_decal_drain_and_match_the_victim_and_death_tick() {
        use crate::{
            client::wounds::WoundQueue,
            injury::Strike,
            net::{Event, Pose},
            playback::Recording,
            sim::{Player, Range, Shot},
        };
        let mut map = Range::default();
        map.5.stations = vec![[-2., -4.], [2., -4.]];
        let end = vec3(2.2, 1.4, -4.);
        let shot = Shot {
            tracer: false,
            hit: None,
            entry: None,
            aim: end,
            eye: Vec3::ZERO,
            muzzle: end + Vec3::Z,
            end,
            strike: Some(Strike {
                region: Region::UpperArm,
                damage: 5,
                remaining: 0,
                count: 2,
            }),
        };
        let mut q = WoundQueue::default();
        q.record_confirmed_strike(Some(9), &shot, 0.);
        q.record_confirmed_strike(None, &shot, 0.);
        q.pending.clear();
        let queued = q.take_fatal_impact(9).unwrap();
        assert_eq!(queued.world_point, end);
        assert!(q.take_fatal_impact(9).is_none());
        assert!(dummy_hit(&map, 0, &q.fatal_dummies).is_none());
        assert_eq!(
            dummy_hit(&map, 1, &q.fatal_dummies).unwrap().world_point,
            end
        );

        let mut recording = Recording::default();
        let mut pose = Pose::of(9, &Player::default());
        recording.push(7, vec![pose]);
        pose.hp = 0;
        recording.push(9, vec![pose]);
        let event = Event {
            victim: Some(9),
            tick: 9,
            id: 2,
            shooter: 3,
            seq: 4,
            shot,
            landed: true,
            rifle: default(),
            rewind: default(),
        };
        recording.event(Event { tick: 7, ..event });
        recording.event(Event {
            victim: Some(2),
            ..event
        });
        assert!(recorded_hit(&recording, 9, 9).is_none());
        recording.event(Event {
            landed: false,
            ..event
        });
        assert!(recorded_hit(&recording, 9, 9).is_none());
        recording.event(event);
        assert!(recorded_hit(&recording, 9, 8).is_none());
        let hit = recorded_hit(&recording, 9, 9).unwrap();
        assert_eq!(hit.world_point, end);
        assert_eq!(hit.shot_dir, Vec3::NEG_Z);
        assert_eq!(hit.victim, queued.victim);
        assert_eq!(hit.region, queued.region);
        assert_eq!(hit.world_point, queued.world_point);
        assert_eq!(hit.shot_dir, queued.shot_dir);
        assert_eq!(hit.damage, queued.damage);
    }

    fn struck(region: Region, point: Vec3, dir: Vec3, elapsed: f32) -> Figure {
        let mut f = Figure::new(&Rig::new(STAND_HEIGHT, 0., 0.), 0., Vec3::ZERO, 0.);
        let flinch = crate::client::wounds::FlinchState {
            region,
            elapsed,
            last_trigger: 0.,
            point,
            dir,
        };
        stagger(&flinch, &Transform::IDENTITY, &mut f);
        f
    }

    #[test]
    fn a_body_shot_soldier_staggers_a_step_the_way_the_bullet_went_and_back() {
        use crate::client::wounds::FLINCH_DURATION;
        let rest = struck(Region::Chest, Vec3::ZERO, Vec3::Z, FLINCH_DURATION);
        let ankles = |f: &Figure| [f.shins[0].end(), f.shins[1].end()];
        // From the front into the right chest: the right boot steps back
        // and the left one stays where it stood.
        let peak = struck(
            Region::Chest,
            vec3(0.1, 1.3, -0.15),
            Vec3::Z,
            0.45 * FLINCH_DURATION,
        );
        let [left, right] = ankles(&peak);
        assert!(right.z - ankles(&rest)[1].z > 0.15, "{right}");
        assert!(left.distance(ankles(&rest)[0]) < 1e-3, "{left}");
        assert!(peak.chest.translation.z > rest.chest.translation.z + 0.05);
        // From the left: the right boot steps out to the right.
        let side = struck(
            Region::Abdomen,
            vec3(-0.15, 1.1, 0.),
            Vec3::X,
            0.45 * FLINCH_DURATION,
        );
        assert!(ankles(&side)[1].x - ankles(&rest)[1].x > 0.15);
        // An arm or head hit steps less, a leg hit buckles instead.
        let arm = struck(
            Region::UpperArm,
            vec3(0.2, 1.3, 0.),
            Vec3::Z,
            0.45 * FLINCH_DURATION,
        );
        let step = |f: &Figure| ankles(f)[1].distance(ankles(&rest)[1]);
        assert!(step(&arm) < 0.8 * step(&peak) && step(&arm) > 0.08);
        let leg = struck(
            Region::Thigh,
            vec3(0.1, 0.6, 0.),
            Vec3::Z,
            0.45 * FLINCH_DURATION,
        );
        assert_eq!(ankles(&leg), ankles(&rest));
        // The step lifts the boot and keeps every bone its length; frame to
        // frame at 60 Hz nothing jumps, and it ends back where it began.
        let mut last = ankles(&rest);
        let mut lifted: f32 = 0.;
        for frame in 0..=(FLINCH_DURATION * 60.).ceil() as usize {
            let f = struck(
                Region::Chest,
                vec3(0.1, 1.3, -0.15),
                Vec3::Z,
                frame as f32 / 60.,
            );
            for leg in 0..2 {
                assert!((f.thighs[leg].length - 0.4).abs() < 0.01);
                assert!((f.shins[leg].length - 0.4).abs() < 0.01);
                assert!(f.thighs[leg].end().distance(f.shins[leg].at.translation) < 1e-3);
            }
            let now = ankles(&f);
            assert!(
                now[1].distance(last[1]) < 0.035,
                "frame {frame}: {} to {}",
                last[1],
                now[1]
            );
            lifted = lifted.max(now[1].y - ankles(&rest)[1].y);
            last = now;
        }
        assert!(
            lifted > 0.03,
            "the boot skids instead of stepping: {lifted}"
        );
        assert!(last[1].distance(ankles(&rest)[1]) < 1e-3);
    }

    #[test]
    fn a_staggering_trunk_bends_over_the_hips_the_way_the_bullet_went() {
        use crate::client::wounds::{FLINCH_DURATION, FlinchState};
        let pose = |point: Vec3, dir: Vec3, elapsed: f32| {
            let mut f = Figure::new(&Rig::new(STAND_HEIGHT, 0., 0.), 0., Vec3::ZERO, 0.);
            let flinch = FlinchState {
                region: Region::Chest,
                elapsed,
                last_trigger: 0.,
                point,
                dir,
            };
            flinch.apply(&Transform::IDENTITY, &mut f);
            stagger(&flinch, &Transform::IDENTITY, &mut f);
            f
        };
        let sternum =
            |f: &Figure| f.chest.transform_point(vec3(0., 0.42, -0.1)) - f.chest.translation;
        // A side hit moves the sternum 9 cm and bends the trunk 11 degrees through the step.
        let (point, dir) = (vec3(-0.15, 1.3, 0.), Vec3::X);
        let rest = pose(point, dir, FLINCH_DURATION);
        for u in [0.18, 0.3, 0.45] {
            let f = pose(point, dir, u * FLINCH_DURATION);
            let lead = (sternum(&f) - sternum(&rest)).dot(dir);
            let up = |f: &Figure| (f.chest.rotation * Vec3::Y).reject_from(Vec3::Y.cross(dir));
            let bend = up(&f).angle_between(up(&rest)).to_degrees();
            assert!(
                (0.083..0.1).contains(&lead),
                "{dir} at {u}: the sternum leads by {lead} m"
            );
            assert!(
                (11. ..13.).contains(&bend),
                "{dir} at {u}: the trunk bends {bend} degrees"
            );
        }
        // At peak front recoil the shoulders sit 6-8 cm behind the pelvis.
        // The trunk tilts about 10 degrees past vertical and the head tips back farther.
        let (point, dir) = (vec3(0.1, 1.3, -0.15), Vec3::Z);
        let rest = pose(point, dir, FLINCH_DURATION);
        let nod = |f: &Figure| (f.head().rotation * Vec3::NEG_Z).y.asin().to_degrees();
        for u in [0.18, 0.3, 0.45] {
            let f = pose(point, dir, u * FLINCH_DURATION);
            let shoulders = [-1., 1.].map(|side| f.arms.transform_point(shoulder(side)));
            let behind = ((shoulders[0] + shoulders[1]) / 2. - f.chest.translation).dot(dir);
            assert!(
                (0.06..0.08).contains(&behind),
                "at {u}: the shoulders are {behind} m behind the pelvis"
            );
            let up = f.chest.rotation * Vec3::Y;
            let tilt = up.dot(dir).atan2(up.y).to_degrees();
            assert!(
                (9. ..12.).contains(&tilt),
                "at {u}: the trunk tilts {tilt} degrees"
            );
            let chin = nod(&f) - nod(&rest);
            assert!(
                (5. ..10.).contains(&chin),
                "at {u}: the head tips back {chin} degrees"
            );
        }
    }
    #[test]
    fn reload_exchange_and_throw_respect_arm_limits() {
        use super::super::{AimSpring, actions};
        use crate::sim;
        for (kind, strength) in [
            ("reload", None),
            ("full throw", Some(1.)),
            ("short throw", Some(0.1)),
        ] {
            let mut last: Option<limits::Turns> = None;
            let mut peak = 0f32;
            for frame in 0..=120 {
                let t = frame as f32 / 60.;
                let reload = if strength.is_none() {
                    (sim::RELOAD_SECONDS - t).max(0.)
                } else {
                    0.
                };
                let mut f = Figure::new(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, reload);
                if let Some(strength) = strength {
                    let charge = if t >= 2. { 0. } else { t.min(strength) };
                    let cooldown = if t < 1. { 0. } else { 2. - t };
                    actions::toss(&mut f, charge, cooldown);
                } else {
                    AimSpring::default().pose(&mut f, 0.);
                }
                check_action(&f);
                let d = f.drivers();
                let now =
                    limits::turns(&d, last.map_or([0.; 2], |old| old.arms.map(|arm| arm.roll)));
                if let Some(old) = last {
                    for i in 0..2 {
                        let (a, b) = (old.arms[i], now.arms[i]);
                        let roll = (b.roll - a.roll + std::f32::consts::PI)
                            .rem_euclid(std::f32::consts::TAU)
                            - std::f32::consts::PI;
                        for (j, delta) in [
                            a.upper.angle_between(b.upper),
                            roll.abs(),
                            (a.flex - b.flex).abs(),
                            a.hand.angle_between(b.hand),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let rate = delta.to_degrees() * 60.;
                            peak = peak.max(rate);
                            assert!(
                                rate <= limits::RATE.to_degrees(),
                                "{kind} frame {frame} arm {i} joint {j} at {rate}°/s"
                            );
                        }
                    }
                }
                last = Some(now);
            }
            println!("{kind} peak {peak:.1}°/s");
        }
    }

    /// Reuse the fall sweep's measurements for actions above the waist.
    pub(in crate::client) fn check_action(f: &Figure) {
        for (name, i, v, lo, hi) in anatomy(&f.drivers()) {
            if matches!(
                name,
                "elbow flex"
                    | "shoulder extension"
                    | "wrist"
                    | "forearm twist"
                    | "spine twist"
                    | "neck yaw"
                    | "neck pitch"
            ) {
                assert!(
                    (lo..=hi).contains(&v),
                    "{name} {i}: {v:.2}° outside {lo}..{hi}"
                );
            }
        }
    }

    /// Every anatomical angle of a drawn frame that the limits bound, in
    /// degrees, measured from the solved skeleton.
    pub(super) fn anatomy(
        d: &crate::skeleton::Drivers,
    ) -> Vec<(&'static str, usize, f32, f32, f32)> {
        use crate::skeleton::*;
        let b = solve(d);
        let at = |i: usize| b[i].translation;
        let chest = d.chest.rotation;
        let pelvis = d.pelvis * chest;
        let mut out = Vec::new();
        let slack = 1.5;
        for (i, side) in [-1f32, 1.].into_iter().enumerate() {
            let [hip, knee, foot] = [
                [UPPERLEG01_L, LOWERLEG01_L, FOOT_L],
                [UPPERLEG01_R, LOWERLEG01_R, FOOT_R],
            ][i];
            let thigh = (at(knee) - at(hip)).normalize();
            let shin = (at(foot) - at(knee)).normalize();
            out.push((
                "knee flex",
                i,
                thigh.angle_between(shin).to_degrees(),
                0.,
                140. + slack,
            ));
            let local = pelvis.inverse() * thigh;
            let flex = (-local.z).atan2(-local.y).to_degrees();
            out.push(("hip flex", i, flex, -15. - slack, 120. + slack));
            let out_deg = (local.x * side).clamp(-1., 1.).asin().to_degrees();
            out.push(("hip abduction", i, out_deg, -25. - slack, 45. + slack));
            let kv =
                Quat::from_rotation_arc(Vec3::NEG_Y, local).inverse() * (pelvis.inverse() * shin);
            if thigh.angle_between(shin) > 15f32.to_radians() {
                let turn = (kv.x * side).atan2(kv.z).to_degrees();
                out.push(("hip turn at the knee", i, turn, -40. - slack, 40. + slack));
            }
            let up = -shin;
            let toe = d.feet[i] * Vec3::NEG_Z;
            out.push((
                "ankle",
                i,
                90. - toe.angle_between(up).to_degrees(),
                -45. - slack,
                20. + slack,
            ));
            let lateral = d.feet[i] * Vec3::X;
            let roll = lateral.dot(up).clamp(-1., 1.).asin().to_degrees();
            out.push(("ankle roll", i, roll, -20. - slack, 20. + slack));

            let [upper, lower, wrist] = [
                [UPPERARM01_L, LOWERARM01_L, WRIST_L],
                [UPPERARM01_R, LOWERARM01_R, WRIST_R],
            ][i];
            let arm = (at(lower) - at(upper)).normalize();
            let fore = (at(wrist) - at(lower)).normalize();
            out.push((
                "elbow flex",
                i,
                arm.angle_between(fore).to_degrees(),
                0.,
                145. + slack,
            ));
            let back = (chest.inverse() * arm).z.asin().to_degrees();
            out.push(("shoulder extension", i, back, -90., 50. + slack));
            let bend = fore
                .angle_between(b[wrist].rotation * forearm(side))
                .to_degrees();
            out.push(("wrist", i, bend, 0., 71. + slack));
            let most = 80.;
            if arm.angle_between(fore) > 30f32.to_radians()
                && let Some(twist) = limits::forearm_twist(side, arm, fore, b[wrist].rotation)
            {
                out.push((
                    "forearm twist",
                    i,
                    twist.to_degrees(),
                    -most - slack,
                    most + slack,
                ));
            }
        }
        let q = chest.inverse() * d.pelvis * chest;
        let twist = (2. * q.y.atan2(q.w)).to_degrees();
        let twist = (twist + 180.).rem_euclid(360.) - 180.;
        out.push(("spine twist", 0, twist, -45. - slack, 45. + slack));
        let (yaw, pitch, _) = (chest.inverse() * d.head.rotation).to_euler(EulerRot::YXZ);
        out.push(("neck yaw", 0, yaw.to_degrees(), -70. - slack, 70. + slack));
        out.push((
            "neck pitch",
            0,
            pitch.to_degrees(),
            -45. - slack,
            45. + slack,
        ));
        out
    }
}
