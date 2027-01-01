//! The M18 in a soldier's hands: where both hands hold it in first person
//! and how other soldiers carry it.
use super::*;
use crate::injury::{self, Figure, RIFLE};

/// The firing hand on the pistol, in the first-person weapon frame. The
/// model already stands at arm's length from the eye.
pub const GRIP: Vec3 = vec3(0., -0.074, -0.420);
/// The magazine's place in the grip.
pub const SEAT: Vec3 = vec3(0., -0.105, -0.412);
/// The support hand wrapped round the firing hand.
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

/// The support glove's morphs: open round the firing hand, closed on a
/// fresh magazine.
pub fn fingers(progress: f32) -> [f32; 6] {
    let (reach, pull) = injury::reload_phases(progress);
    let closed = 0.6 + 0.4 * reach;
    [0., 0., 0., 1. - closed, closed * (1. - pull), closed * pull]
}

/// Brings both hands and the elbows to the pistol, held out in front.
pub fn hold(figure: &mut Figure) {
    figure.pistol = true;
    let grip = RIFLE + GRIP + figure.raise;
    let (_, _, support) = support(figure.reload);
    figure.hands = [RIFLE + support.translation + figure.raise, grip];
    for (i, side) in [(0, -1.), (1, 1.)] {
        let shoulder = injury::shoulder(side);
        figure.elbows[i] = shoulder.lerp(figure.hands[i], 0.48) + vec3(side * 0.05, -0.09, 0.02);
    }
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
        for step in 0..=20 {
            let sum: f32 = fingers(step as f32 / 20.).iter().sum();
            assert!((sum - 1.).abs() < 1e-4);
        }
    }
}
