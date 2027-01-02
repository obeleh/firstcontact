//! The M18 in a soldier's hands: where both hands hold it in first person
//! and how other soldiers carry it.
use super::*;
use crate::injury::{self, Figure, RIFLE};

/// The firing hand on the pistol, in the first-person weapon frame. The
/// model already stands at arm's length from the eye.
pub const GRIP: Vec3 = vec3(0., -0.074, -0.420);
/// The magazine's place in the grip.
pub const SEAT: Vec3 = vec3(0., -0.105, -0.412);
/// Both gloves shaped round the pistol, by `scripts/make-pistol-hands.py`:
/// the support hand, which closes on a magazine, then the firing hand. They
/// stand at [`GRIP`].
pub const GLOVES: &str = "kit/hands-pistol.glb";
/// The support glove's wrist in its own frame.
pub const WRIST: Vec3 = vec3(-0.066, -0.058, 0.066);
/// Where the support glove holds a magazine, from the magazine's place.
const BELOW_MAGAZINE: Vec3 = vec3(0., -0.050, 0.);
/// The support hand wrapped round the firing hand, as others see it.
const SUPPORT: Vec3 = vec3(0., -0.115, -0.455);
/// The support glove turns upright to close round a grip, as round a
/// rifle's magazine.
const UPRIGHT: f32 = 1.25;
/// Turns the resting glove so its fingers cross the front of the grip.
const WRAP: f32 = -0.5;

/// The soldiers with the pistol in hand, as their poses show.
#[derive(Resource, Default)]
pub struct Held(pub Vec<u64>);

/// The magazine and its tilt, then the support hand, `progress` of the way
/// through a reload.
pub fn support(progress: f32) -> (Vec3, f32, Transform) {
    let (reach, pull) = injury::reload_phases(progress);
    let mag = SEAT + vec3(-0.05, -0.20, 0.05) * pull;
    let arc = vec3(-0.03, -0.03, 0.) * (reach * (1. - reach) * 4.);
    let hand = SUPPORT.lerp(mag - Vec3::Y * 0.055, reach) + arc;
    (
        mag,
        -0.28 * pull,
        Transform::from_translation(hand).with_rotation(Quat::from_euler(
            EulerRot::YXZ,
            WRAP * (1. - reach),
            UPRIGHT,
            0.,
        )),
    )
}

/// The shooter's own support glove, `progress` of the way through a reload,
/// and how far it has closed from the grip to a fist round the magazine.
pub fn glove(progress: f32) -> (Transform, f32) {
    let (reach, _) = injury::reload_phases(progress);
    let (mag, ..) = support(progress);
    // Out to the left first, clear of the firing hand's fingers.
    let arc = vec3(-0.05, -0.03, -0.01) * (reach * (1. - reach) * 4.);
    let hand = GRIP.lerp(mag + BELOW_MAGAZINE, reach) + arc;
    (Transform::from_translation(hand), reach)
}

/// Centre of the support glove against the firing fingers.
pub(super) const WRAP_PAD: Vec3 = vec3(-0.048, -0.046, -0.012);

/// Keep the heel behind the back strap, clear of the support fingertips.
pub(super) const FIRING_PAD: Vec3 = vec3(0.023, -0.026, 0.012);

/// Brings both hands and the elbows to the pistol, held out in front.
pub fn hold(figure: &mut Figure) {
    figure.pistol = true;
    use crate::skeleton::grip_rotation;
    use kit::contact::{brace, upright};
    let origin = RIFLE + figure.raise;
    let (reach, _) = injury::reload_phases(figure.reload);
    let (_, _, support) = support(figure.reload);
    let wrap = GRIP + WRAP_PAD;
    figure.hands = [
        origin + wrap.lerp(support.translation, reach),
        origin + GRIP + FIRING_PAD,
    ];
    // Keep the existing magazine tilt and cant during the exchange.
    let [left, right] = [-1., 1.].map(|s| upright(s) * grip_rotation(s).inverse());
    figure.rolls = [left.slerp(support.rotation, reach), right];
    brace(figure);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::injury::Rig;

    #[test]
    fn both_hands_meet_on_the_pistol_and_reach_it() {
        for aim in [0., 1.] {
            let mut figure = Figure::with_aim(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0., aim);
            hold(&mut figure);
            assert!(figure.hands[0].distance(figure.hands[1]) < 0.09);
            for (i, side) in [(0, -1.), (1, 1.)] {
                let reach = injury::shoulder(side).distance(figure.hands[i]);
                assert!((0.3..0.68).contains(&reach), "{reach} m");
            }
        }
    }

    #[test]
    fn a_reload_ends_where_it_began() {
        let (start, end) = (support(0.), support(1.));
        assert_eq!((start.0, end.0), (SEAT, SEAT));
        assert!(start.2.translation.distance(SUPPORT) < 1e-6);
        assert!(end.2.translation.distance(SUPPORT) < 1e-6);
        let out = support(0.45);
        assert!(out.0.y < SEAT.y - 0.15, "the magazine leaves the grip");
        // The glove wraps the grip at both ends and follows the magazine.
        for at in [0., 1.] {
            let (hand, closed) = glove(at);
            assert!(hand.translation.distance(GRIP) < 1e-6 && closed < 1e-6);
        }
        let (hand, closed) = glove(0.45);
        assert!(closed > 0.95 && hand.translation.distance(out.0) < 0.06);
    }
}
