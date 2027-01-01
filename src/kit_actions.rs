//! Drawn action beats, sampled from the simulation's existing timers.
use super::{Figure, collapse};
use crate::{injury, sim, skeleton};
use bevy::prelude::*;

fn ease(t: f32) -> f32 {
    let v = t.clamp(0., 1.);
    v * v * (3. - 2. * v)
}

/// The well is clear when the old magazine leaves the support hand.
const DROP: f32 = 0.36;

pub(super) fn magazine(f: &Figure, spare: bool) -> Transform {
    let at = |t: f32| {
        let pivot = injury::RIFLE + injury::GRIP + f.raise;
        let (mag, angle, ..) = injury::reload_pose(t);
        let turn = injury::reload_cant(t);
        Transform::from_translation(pivot + turn * (mag - injury::GRIP))
            .with_rotation(turn * Quat::from_rotation_x(angle))
    };
    if spare {
        // The discarded magazine retains the downward velocity of the pull.
        // Fall vertically even with the rifle canted or aiming up a slope.
        let seconds = ((f.reload - DROP) * sim::RELOAD_SECONDS).max(0.);
        let mut old = at(DROP);
        old.translation += vec3(-0.15, 0., -0.18) * seconds
            + f.arms.rotation.inverse() * Vec3::NEG_Y * (seconds + 4.905 * seconds * seconds);
        old.rotation *= Quat::from_rotation_x(-5. * seconds);
        return old;
    }
    let mag = at(f.reload);
    if f.reload < DROP || f.reload >= 0.60 || f.prone > 0.5 {
        return mag;
    }
    // Draw the replacement from the carrier as the hand comes back in.
    let pocket = f.arms.rotation.inverse()
        * (f.chest.transform_point(vec3(0., 0.235, -0.272)) - f.arms.translation);
    let pull = ease((f.reload - 0.47) / 0.13);
    Transform::from_translation(pocket.lerp(mag.translation, pull))
        .with_rotation(Quat::from_rotation_x(0.61).slerp(mag.rotation, pull))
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
    if (DROP..0.60).contains(&f.reload) && f.prone <= 0.5 {
        let fresh = magazine(f, false);
        let held = fresh.transform_point(Vec3::NEG_Y * 0.078);
        let take = ease((f.reload - DROP) / 0.11) * (1. - ease((f.reload - 0.47) / 0.13));
        f.hands[0] += (held - f.hands[0]).clamp_length_max(0.055) * take;
    }
    f.hands[1] += turn * Vec3::NEG_Z * 0.008;
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        let wrist = skeleton::wrist(side, f.hands[i], f.hand_rotations()[i]);
        f.elbows[i] = skeleton::elbow(f.shoulders[i], wrist, f.elbows[i]);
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
    let through = ease(elapsed / 0.34);
    let down = ease((elapsed - 0.27) / 0.32);
    let recover = ease((elapsed - 0.59) / 0.4);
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

pub(super) fn falling(f: &Figure) -> bool {
    f.prone <= 0.5
        && f.reload >= DROP
        && f.reload < 0.7
        && f.arms.transform_point(magazine(f, true).translation).y > 0.05
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::injury::Rig;

    #[test]
    fn spent_magazine_falls_clear_while_the_replacement_comes_up() {
        let mut previous = f32::INFINITY;
        let mut apart = 0;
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
            let active = magazine(&f, false);
            assert!(before.distance(f.hands[0]) < 0.056);
            if falling(&f) {
                let discarded = magazine(&f, true);
                let y = f.arms.transform_point(discarded.translation).y;
                assert!(y < previous && y > 0.);
                previous = y;
                if active.translation.distance(discarded.translation) > 0.20 {
                    apart += 1;
                }
            }
            if (0.46..0.71).contains(&f.reload) {
                let grasp = active.transform_point(Vec3::NEG_Y * 0.07);
                assert!(
                    grasp.distance(f.hands[0]) < 0.06,
                    "frame {frame}: {grasp} {:?}",
                    f.hands[0]
                );
            }
            if frame == 90 {
                assert!(!falling(&f));
                assert!(
                    active
                        .translation
                        .distance(injury::RIFLE + f.raise + injury::MAG)
                        < 1e-5
                );
            }
        }
        assert!(apart >= 8);
    }
}
