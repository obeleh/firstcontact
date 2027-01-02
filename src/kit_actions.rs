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
pub(super) const SEAT: f32 = 0.77;

pub(super) fn pouch(f: &Figure) -> Transform {
    let relative = f.arms.rotation.inverse();
    let chest = Transform::from_translation(relative * (f.chest.translation - f.arms.translation))
        .with_rotation(relative * f.chest.rotation);
    if f.prone > 0.5 {
        // Draw from inside the shoulder buckle, clear of the webbing.
        return chest * Transform::from_xyz(-0.045, 0.39, -0.20);
    }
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
    let (mag, angle, ..) = injury::reload_pose(if f.prone > 0.5 { 1. } else { phase });
    let turn = injury::reload_cant(phase);
    Transform::from_translation(pivot + turn * (mag - injury::GRIP))
        .with_rotation(turn * Quat::from_rotation_x(angle))
}

pub(super) fn magazine(f: &Figure) -> Transform {
    let mag = pulled(f, f.reload);

    if f.reload < DROP || f.reload >= SEAT {
        return mag;
    }
    if f.prone > 0.5 {
        return carried(f, travel((f.reload - TAKE) / (SEAT - TAKE)));
    }
    let fresh = pouch(f);
    let pull = ease((f.reload - CLEAR) / (SEAT - CLEAR));
    Transform::from_translation(fresh.translation.lerp(mag.translation, pull) + insertion(pull))
        .with_rotation(fresh.rotation.slerp(mag.rotation, pull))
}

// With the stock planted there is no room to withdraw an empty
// vertically. Release it under gravity while reaching around the left
// pouch. Keep a little speed through the lip and the push into the well.
fn travel(t: f32) -> f32 {
    t.clamp(0., 1.).lerp(ease(t), 0.45)
}

pub(super) const CUP: Vec3 = vec3(-0.017, -0.070, -0.023);

fn carried(f: &Figure, t: f32) -> Transform {
    let from = pouch(f);
    let to = pulled(f, SEAT);
    let turn = from.rotation.slerp(to.rotation, t);
    let palm = from.transform_point(CUP).lerp(to.transform_point(CUP), t)
        + vec3(-0.011, -0.052, -0.021) * (4. * t * (1. - t));
    Transform::from_translation(palm - turn * CUP).with_rotation(turn)
}

/// Start and finish on the planted pose, keeping the firing elbow on
/// its support. Swing the free elbow out to leave room for the wrist
/// between the ground and the pouches. Keep the glove on the same
/// magazine ribs from pickup through seating.
pub(super) fn prone_reload(f: &mut Figure, phase: f32) {
    let start = f.hand_rotations();
    f.reload = phase;
    let cant = injury::reload_cant(phase);
    let pivot = injury::RIFLE + injury::GRIP + f.raise;
    f.hands[1] = pivot + cant * (f.hands[1] - pivot);
    let reach = travel(phase / TAKE);
    let insert = travel((phase - TAKE) / (SEAT - TAKE));
    let back = ((phase - SEAT) / (1. - SEAT)).max(0.);
    let mag = carried(f, insert);
    let guard = f.hands[0];
    let grasp = mag.transform_point(CUP);
    f.hands[0] = guard.lerp(grasp, reach).lerp(guard, back)
        + vec3(0.053, -0.030, -0.112) * (4. * reach * (1. - reach))
        + vec3(-0.017, -0.002, 0.) * (4. * back * (1. - back));
    let cup = mag.rotation
        * skeleton::hand_turn(-1., vec3(0.471, -0.677, 0.565), vec3(0.792, 0.607, 0.067));
    let hand = start[0].slerp(cup, reach).slerp(start[0], back);
    let pole =
        f.shoulders[0] + vec3(-0.378, -0.177, -0.076).lerp(vec3(-0.112, -0.186, -0.192), insert);
    f.elbows[0] = f.elbows[0].lerp(pole, reach * (1. - back));
    for (i, turn) in [hand, cant * start[1]].into_iter().enumerate() {
        let side = [-1., 1.][i];
        f.rolls[i] = turn * f.hand_rotations()[i].inverse() * f.rolls[i];
        let wrist = skeleton::wrist(side, f.hands[i], turn);
        f.elbows[i] = skeleton::elbow(f.shoulders[i], wrist, f.elbows[i]);
    }
    super::align_wrist(f, 0);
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

const PIN_OUT: f32 = 0.22;
const QUICK_PULL_RATE: f32 = 2.;

/// Pull the pin along the fuse before separating the hands. On a
/// quick release the start of the throwing stroke finishes the pull.
pub(super) fn pull(charge: f32, elapsed: f32) -> f32 {
    ease((charge + elapsed * QUICK_PULL_RATE) / PIN_OUT)
}

fn arm(f: &mut Figure, i: usize, angles: Vec4) {
    // Chest-space azimuth, elevation, elbow plane and bend in degrees.
    // Defining the plane explicitly keeps the elbow on the same side
    // of the arm when the hand passes over the shoulder.
    let [yaw, up, roll, bend] = angles.to_array().map(f32::to_radians);
    let frame = f.arms.rotation.inverse()
        * f.chest.rotation
        * Quat::from_euler(EulerRot::YXZ, -yaw, up, roll);
    let upper = frame * Vec3::NEG_Z;
    let fore = frame * Quat::from_rotation_x(bend) * Vec3::NEG_Z;
    let elbow = f.shoulders[i] + upper * skeleton::UPPER_ARM;
    let wrist = elbow + fore * skeleton::FOREARM;
    let side = [-1., 1.][i];
    let turn = Quat::from_rotation_arc(skeleton::forearm(side), fore);
    let twist = collapse::limits::forearm_twist(side, upper, fore, turn).unwrap_or_default();
    let hand = Quat::from_axis_angle(fore, side * 0.32 - twist) * turn;
    f.rolls[i] = hand * skeleton::grip_rotation(side).inverse();
    f.hands[i] = wrist - skeleton::wrist(side, Vec3::ZERO, hand);
    f.elbows[i] = elbow;
}

/// Seat the support index on the ring while the arms are together.
/// Use the same curled finger and fuse offset as the drawn glove.
fn hook(f: &mut Figure, pull: f32, weight: f32) {
    use skeleton::*;
    static INDEX: std::sync::LazyLock<Vec3> = std::sync::LazyLock::new(|| {
        let mut d = rest_drivers();
        d.fingers[0][1] = HOOK;
        let b = solve(&d);
        let at = b[FINGER2_2_L]
            .translation
            .lerp(b[FINGER2_3_L].translation, 0.6);
        b[WRIST_L].rotation.inverse() * (at - b[WRIST_L].translation)
    });
    let [left, right] = f.hand_rotations();
    let grip =
        Transform::from_translation(f.hands[1]).with_rotation(right * grip_rotation(1.).inverse());
    let ring = grip.transform_point(super::frag::ring_in_glove(pull));
    let wrist = wrist(-1., f.hands[0], left);
    // Turn the free knuckles away from the spoon about the hooked
    // index. Unwind the palm as the hands part.
    let turn = Quat::from_scaled_axis(grip.rotation * vec3(0.40, 0.36, -0.18) * weight);
    f.rolls[0] = turn * f.rolls[0];
    let goal = wrist.lerp(ring - turn * left * *INDEX, weight);
    f.elbows[0] = elbow(f.shoulders[0], goal, f.elbows[0]);
    f.hands[0] = goal + turn * (f.hands[0] - wrist);
}

pub(super) const HOOK: f32 = 0.85;

/// Load the rear shoulder, turn through the hips and extend the arm
/// overhand. Only start crossing down after the glove releases.
pub(super) fn toss(f: &mut Figure, charge: f32, cooldown: f32) {
    let elapsed = if cooldown > 0. {
        sim::FRAG_COOLDOWN_SECONDS - cooldown
    } else {
        0.
    };
    let pin = pull(charge, elapsed);
    let wind = ease((charge - PIN_OUT) / (1. - PIN_OUT));
    let wait = (PIN_OUT - charge).max(0.) / QUICK_PULL_RATE;
    let send = ((elapsed - wait) / (THROW_RELEASE - wait)).clamp(0., 1.);
    let carry = ((elapsed - THROW_RELEASE) / 0.045).clamp(0., 1.);
    let down = ease((elapsed - THROW_RELEASE) / 0.31);
    let recover = ease((elapsed - 0.65) / 0.35);
    let coil = (-0.32 * wind).lerp(0.23, ease(send)).lerp(0.34, down) * (1. - recover);
    let old = f.chest.rotation;
    f.chest.rotation *= Quat::from_rotation_y(coil);
    let turn = f.chest.rotation * old.inverse();
    f.pelvis *= turn.inverse();
    f.glance -= coil;
    for shoulder in &mut f.shoulders {
        let at = f.arms.transform_point(*shoulder) - f.chest.translation;
        *shoulder += f.arms.rotation.inverse() * (turn * at - at);
    }

    let ready = vec4(20., -72., 45., 103.);
    let cocked = vec4(56., -5., 0., 84.);
    let release = vec4(15., 0., 15., 32.).lerp(vec4(16., 26., 0., 18.), wind);
    let across = vec4(-12., -35., 10., 53.);
    let extension = vec4(-3., 2., 0., -4.) * (carry * (2. - carry));
    let send_arm = (ready.lerp(cocked, wind).lerp(release, send) + extension)
        .lerp(across, down)
        .lerp(ready, recover);

    let meet = vec4(-14., -54., -53., 98.);
    let lead = vec4(-15., -27., -8., 55.);
    let tuck = vec4(-22., -78., -32., 90.);
    let clear = ease((charge + elapsed * QUICK_PULL_RATE - 0.2) / 0.24);
    let support = meet
        .lerp(lead, wind)
        .lerp(tuck, ease(send))
        .lerp(meet, recover);
    arm(f, 0, support);
    arm(f, 1, send_arm);
    // Set the shoulders before joining the support index to the ring.
    super::follow_elevation(f, [1.; 2], true);
    let weight = 1. - clear * (1. - recover);
    if weight > 0. {
        // On a quick release the index withdraws from the original fuse
        // position even as the throwing hand accelerates away.
        arm(f, 1, ready);
        hook(f, pin * (1. - recover), weight);
        arm(f, 1, send_arm);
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
