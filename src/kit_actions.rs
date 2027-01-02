//! Drawn action beats, sampled from the simulation's existing timers.
use super::{Figure, collapse};
use crate::{injury, sim, skeleton};
use bevy::prelude::*;

fn ease(t: f32) -> f32 {
    let v = t.clamp(0., 1.);
    v * v * (3. - 2. * v)
}

/// The empty has travelled 95 mm down the well at this point. It is
/// already free while the opening glove follows through underneath it.
pub(super) const DROP: f32 = 0.32;
const FOLLOW_THROUGH: f32 = 0.34;
pub(super) const TAKE: f32 = 0.45;
pub(super) const CLEAR: f32 = 0.565;
const SEAT: f32 = 0.77;

pub(super) fn pouch(f: &Figure) -> Transform {
    let relative = f.arms.rotation.inverse();
    let chest = Transform::from_translation(relative * (f.chest.translation - f.arms.translation))
        .with_rotation(relative * f.chest.rotation);
    // Keep the new magazine behind the canvas until the hand has
    // reached the left pouch. Lift the base over the lip before turning.
    let up = ease((f.reload - TAKE) / (CLEAR - TAKE));
    chest
        * Transform::from_xyz(-0.078, 0.239 + 0.192 * up, -0.16 - 0.128 * up)
            .with_rotation(Quat::from_rotation_x(-0.55 * up))
}

// Come under the receiver before pushing straight into the well.
// Carry the glove and the magazine through the same arc.
fn insertion(t: f32) -> Vec3 {
    vec3(0., -0.070, -0.041) * (4. * t * (1. - t))
}

pub(super) fn pulled(f: &Figure, phase: f32) -> Transform {
    let pivot = injury::RIFLE + injury::GRIP + f.raise;
    let (mag, angle, ..) = injury::reload_pose(phase);
    let turn = injury::reload_cant(phase);
    Transform::from_translation(pivot + turn * (mag - injury::GRIP))
        .with_rotation(turn * Quat::from_rotation_x(angle))
}

pub(super) fn magazine(f: &Figure) -> Transform {
    let mag = pulled(f, f.reload);

    if f.reload < DROP || f.reload >= SEAT || f.prone > 0.5 {
        return mag;
    }
    let fresh = pouch(f);
    let pull = ease((f.reload - CLEAR) / (SEAT - CLEAR));
    Transform::from_translation(fresh.translation.lerp(mag.translation, pull) + insertion(pull))
        .with_rotation(fresh.rotation.slerp(mag.rotation, pull))
}

/// Keep both wrists on their grips through the cant. The support palm
/// rolls off the guard into the magazine cup, then unwinds to the guard.
pub(super) fn reload(f: &mut Figure, support: Quat, pad: Vec3) {
    let (reach, _) = injury::reload_phases(f.reload);
    let turn = injury::reload_cant(f.reload);
    let original = f.hand_rotations()[0];
    let grip = turn * support;
    let adjusted = grip.slerp(original, reach);
    f.rolls[0] = adjusted * original.inverse() * f.rolls[0];
    f.hands[0] += turn * pad * (1. - reach);
    if (DROP..SEAT).contains(&f.reload) && f.prone <= 0.5 {
        let fresh = pouch(f);
        let held = fresh.transform_point(Vec3::NEG_Y * 0.055);
        let meet = ease((f.reload - FOLLOW_THROUGH) / (TAKE - FOLLOW_THROUGH));
        let out = ease((f.reload - TAKE) / (CLEAR - TAKE));
        let join = ease((f.reload - CLEAR) / (SEAT - CLEAR));
        let lip = fresh.transform_point(vec3(-0.006, 0.013, -0.09));
        f.hands[0] = f.hands[0].lerp(lip.lerp(held, out), meet * (1. - join)) + insertion(join);
    }
    f.hands[1] += turn * Vec3::NEG_Z * 0.008;
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        let wrist = skeleton::wrist(side, f.hands[i], f.hand_rotations()[i]);
        f.elbows[i] = skeleton::elbow(f.shoulders[i], wrist, f.elbows[i]);
    }
}

/// The glove reaches the end of the forward stroke on the drawn clock.
pub(super) const THROW_RELEASE: f32 = 0.34;
const RECOVER: f32 = 0.59;

pub(super) fn opening(through: f32) -> f32 {
    // Roll the grenade off the fingertips, then keep the hand open until
    // the arm has swept down across the body.
    ((through - 0.18) / 0.24).clamp(0., 1.) * (1. - ease((through - RECOVER) / 0.4))
}

pub(super) fn throw_fingers(through: f32, d: &mut skeleton::Drivers) {
    let open = opening(through);
    for (curl, relaxed) in d.fingers[1].iter_mut().zip([0.16, 0.03, 0.06, 0.10, 0.15]) {
        *curl = curl.lerp(relaxed, open);
    }
}

/// A bent arm leads a charged throw. The other reaches forward to balance
/// it and comes back as the throwing arm crosses the shoulder line.
pub(super) fn toss(f: &mut Figure, charge: f32, cooldown: f32) {
    let elapsed = if cooldown > 0. {
        sim::FRAG_COOLDOWN_SECONDS - cooldown
    } else {
        0.
    };
    let through = ease(elapsed / THROW_RELEASE);
    let down = ease((elapsed - 0.27) / 0.32);
    let recover = ease((elapsed - RECOVER) / 0.4);
    let wind = ease(charge);
    let free = vec3(0.06, -0.22, -0.30);
    let ready = vec3(0.05, -0.14, -0.32);
    let out = vec3(0.10, -0.06, -0.45);
    let cocked = vec3(0.225, 0.18, 0.035);
    let lead = free
        .lerp(out, wind)
        .lerp(vec3(-0.05, -0.36, -0.16), through)
        .lerp(free, recover);
    let send = ready
        .lerp(cocked, wind)
        .slerp(vec3(0.08, 0.15, -0.49), through)
        .lerp(vec3(-0.14, -0.22, -0.39), down)
        .lerp(ready, recover);
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        let shoulder = f.shoulders[i];
        let wrist = shoulder + [lead, send][i];
        let pole = shoulder + vec3(side * 0.18, -0.27, 0.05);
        let elbow = skeleton::elbow(shoulder, wrist, pole);
        let upper = (elbow - shoulder).normalize();
        let fore = (wrist - elbow).normalize();
        // Keep the thumb up across the crook of the elbow. Both hands
        // travel with the forearms instead of keeping a rifle-grip bend.
        let along = skeleton::forearm(side);
        let turn = Quat::from_rotation_arc(along, fore);
        let twist = collapse::limits::forearm_twist(side, upper, fore, turn).unwrap_or_default();
        let hand = Quat::from_axis_angle(fore, side * 0.32 - twist) * turn;
        f.rolls[i] = hand * skeleton::grip_rotation(side).inverse();
        f.hands[i] = wrist - skeleton::wrist(side, Vec3::ZERO, hand);
        f.elbows[i] = elbow;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::injury::Rig;

    #[test]
    fn spent_magazine_falls_clear_while_the_replacement_comes_up() {
        let mut previous = f32::INFINITY;
        let mut spent = super::super::handling::Magazine::default();
        let map = sim::Range::default();
        let mut apart = 0;
        let mut last: Option<Vec3> = None;
        let mut reach = f32::INFINITY;
        let mut drawn = false;
        let mut under_well = false;
        for frame in 0..=90 {
            let time = frame as f32 / 60.;
            let mut f = Figure::new(
                &Rig::new(1.75, 0., 0.),
                0.,
                Vec3::ZERO,
                sim::RELOAD_SECONDS - time,
            );
            let before = f.hands[0];
            super::super::AimSpring::default().pose(&mut f, 0.);
            let active = magazine(&f);
            let palm = f.hands[0];
            if let Some(prev) = last {
                assert!(
                    palm.distance(prev) < 0.04,
                    "frame {frame}: jumped from {prev} to {palm}"
                );
            }
            last = Some(palm);
            // The simulation's hand tracks the well. Only leave that
            // path for the trip to the carrier and back.
            if !(DROP..SEAT).contains(&f.reload) {
                assert!(before.distance(palm) < 0.056);
            }
            let chest = |point| {
                f.chest.rotation.inverse() * (f.arms.transform_point(point) - f.chest.translation)
            };
            if (DROP..TAKE).contains(&f.reload) {
                let lip = vec3(-0.078, 0.26, -0.225);
                reach = reach.min(chest(palm).distance(lip));
                assert!(chest(active.translation).z > lip.z);
            }
            if (TAKE..SEAT).contains(&f.reload) {
                let base = active.transform_point(Vec3::NEG_Y * 0.17);
                drawn |= chest(base).y > 0.27;
                if drawn {
                    let well = injury::RIFLE + f.raise + injury::MAG;
                    let delta = active.translation - well;
                    under_well |= delta.z.abs() < 0.035 && delta.y < -0.07;
                }
            }
            if let Some(discarded) = spent.update(Transform::IDENTITY, &f, f.reload, 1. / 60., &map)
            {
                let y = f.arms.transform_point(discarded.translation).y;
                assert!(y <= previous + 1e-5 && y > 0.);
                previous = y;
                if active.translation.distance(discarded.translation) > 0.20 {
                    apart += 1;
                }
            }
            if (TAKE..SEAT).contains(&f.reload) {
                // Start on the top front edge, then cup the exposed body.
                let rim = vec3(0., 0., -0.035);
                let grip = rim.lerp(Vec3::NEG_Y * 0.07, ease((f.reload - TAKE) / (CLEAR - TAKE)));
                let grasp = active.transform_point(grip);
                assert!(
                    grasp.distance(f.hands[0]) < 0.06,
                    "frame {frame}: {grasp} {:?}",
                    f.hands[0]
                );
            }
            if frame == 90 {
                assert!(previous < 0.08);
                assert!(
                    active
                        .translation
                        .distance(injury::RIFLE + f.raise + injury::MAG)
                        < 1e-5
                );
            }
        }
        assert!(apart >= 8);
        assert!(
            under_well,
            "the fresh magazine must clear the receiver before insertion"
        );
        assert!(
            reach < 0.035 && drawn,
            "pouch lip {reach} m, cleared {drawn}"
        );
    }
}
