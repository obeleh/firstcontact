//! Ground contacts shared by the displayed soldier and bullet rewind.
//! Work in the soldier frame, where the support plane is at y = 0.
use super::Pose;
use crate::injury::{self, Figure, Limb, Limp};
use bevy::prelude::*;

const LEG: f32 = 0.4;
const PAD: f32 = 0.088;
#[cfg(test)]
// Lowest corner of the four modular stocks with the muzzle up.
const BUTT: Vec3 = vec3(0., -0.13024, -0.0668);

fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Keep the vertical component and spend the remaining length in the
// horizontal plane. The boot lies on its inside edge in full prone.
fn reach(direction: Vec3, dy: f32) -> Vec3 {
    let run = (LEG * LEG - dy * dy).max(0.).sqrt();
    direction.with_y(0.).normalize_or(Vec3::Z) * run + Vec3::Y * dy
}

const SIDES: [f32; 2] = [-1., 1.];

// Metres above the floor at each stage of the boot roll. Support passes
// from the flexed toe to the rigid cap, then around the welt. These are
// the extreme points of the same scaled boot, in ankle coordinates.
fn clearance(up: Vec3) -> f32 {
    let edge = up.x.abs();
    let ball = 0.066 * up.y + 0.130 * up.z + 0.050 * edge;
    let toe = (0.057 * up.y + 0.237 * up.z)
        .max(0.050 * up.y + 0.237 * up.z + 0.017 * edge)
        .max(0.045 * up.y + 0.226 * up.z + 0.036 * edge)
        .max(0.054 * up.y + 0.216 * up.z + 0.043 * edge)
        .max(0.054 * up.y + 0.187 * up.z + 0.054 * edge);

    ball.lerp(toe, ease((0.91 - up.y) / 0.56))
}

struct Leg {
    hip: Vec3,
    knee: Vec3,
    line: Vec3,
    height: f32,
}

impl Leg {
    // At the start of the drop the left boot is ahead, the right heel
    // already up. Ease out of the walking step before taking the load.
    fn fold(&mut self, p: &Pose, velocity: Vec3, i: usize, lead: bool, free: bool, t: f32) -> f32 {
        let side = SIDES[i];
        let weight = ease(t);
        let thigh = self.knee - self.hip;
        let crouch = injury::Rig::new(1.25, p.lean, 0.).limping(p.limp);
        let ([mut a, mut b, mut c], mut pitch) = crouch.leg(side, p.stride, velocity);
        if velocity != Vec3::ZERO {
            let ([aa, bb, cc], pp) = crouch.leg(side, p.stride, Vec3::ZERO);
            let settle = ease(t / 0.36);
            a = a.lerp(aa, settle);
            b = b.lerp(bb, settle);
            c = c.lerp(cc, settle);
            pitch = pitch.lerp(pp, settle);
        }
        // Rotate the thigh over the pad, then unfold the lower leg.
        // Reversing the same arc brings the boots back under the pack.
        let angle = |v: Vec3| v.z.atan2(-v.y);
        // Lead the drop with the toe roll. Unfold while the knee
        // still carries weight, leaving less hip travel for the last
        // part of the drop (and the first part of the push up).
        let moving = injury::crawl_blend(1., velocity / 3.);
        let mid = 4. * t * (1. - t);
        let bias = if i == 0 {
            -0.97 + 1.20 * t + mid * (0.86 - 0.51 * (2. * t - 1.) - 0.58 * (1. - ease(t / 0.44)))
        } else {
            -0.04 - 0.16 * t
                + mid * (0.50 + 0.52 * (2. * t - 1.) - 0.14 * moving)
                + 0.56 * ease((t - 0.56) / 0.44) * moving
        };
        let u = t + t * (1. - t) * bias;
        // Hold the thigh back once the knee is down. Sweeping it at
        // full speed while the hips settle closes the knee too fast.
        let late = (std::f32::consts::PI * ((t - 0.49) / 0.32).clamp(0., 1.)).sin();
        let u = u - [0.02, 0.05][i] * late * late;
        let theta = angle(b - a).lerp(angle(thigh), u);
        let x = (b.x - a.x).lerp(thigh.x, weight)
            + side
                * (if lead {
                    -0.007
                } else if free {
                    0.135 - 0.011 * moving
                } else {
                    0.105
                })
                * mid
                * mid;
        let radius = (LEG * LEG - x * x).max(0.).sqrt();
        self.knee = self.hip + vec3(x, -radius * theta.cos(), radius * theta.sin());

        // The shin follows the opening knee. A trailing boot has to
        // clear the other boot before it can lie flat behind the hip.
        self.height = c.y.lerp(self.height, t);
        self.line = (c - b).lerp(self.line, t);
        self.line.x += side * 0.018 * ease(t / 0.24) * (1. - ease((t - 0.20) / 0.24));
        if free {
            let trail = 0.839 + 0.033 * moving;
            self.line.x +=
                side * (if side > 0. {
                    0.124
                } else {
                    0.092 + 0.018 * moving
                }) * ease((t - 0.42) / 0.38)
                    * (1. - ease((t - trail) / (1. - trail)));
        }
        // The forward ankle starts almost directly below the knee.
        // Rolling it up early forces the shin through a large turn.
        let roll = if i == 0 {
            let toe = (t / 0.655).min(1.);
            toe + 0.14 * toe * (1. - toe)
        } else {
            t + 0.89 * t * (1. - t)
        };
        pitch.lerp(1.65, roll)
    }

    fn rest(&mut self, side: f32, floor: f32) {
        if self.knee.y < floor {
            // Let the knee open sideways when the thigh would otherwise
            // pass through the ground. Keep the fore/aft sweep continuous.
            let dy = floor - self.hip.y;
            let z = self.knee.z - self.hip.z;
            let x = (LEG * LEG - dy * dy - z * z).max(0.).sqrt();
            self.knee = self.hip + vec3(side * x, dy, z);
        }
    }

    fn apply(&self, f: &mut Figure, i: usize, by: Vec3) {
        let knee = self.knee + by;
        f.thighs[i] = Limb::between(self.hip + by, knee);
        let shin = |height: f32| Limb::between(knee, knee + reach(self.line, height - knee.y));
        f.shins[i] = shin(self.height);
        // The boot's orientation depends on the shin, which itself
        // depends on the floor. Lying down, rest the boot's lowest edge
        // on the ground, `height` less the 104 mm of a flat inside edge
        // above it.
        for _ in 0..2 {
            let up = f.boot(SIDES[i]).inverse() * Vec3::Y;
            let floor = clearance(up);
            f.shins[i] = shin(if f.prone < 1. {
                self.height.max(floor)
            } else {
                floor + self.height - 0.104
            });
        }
    }
}

pub(super) fn legs(f: &mut Figure, p: &Pose) {
    if f.prone == 0. || f.climbing {
        return;
    }
    let hurt = match p.limp {
        Limp::Left => Some(0),
        Limp::Right => Some(1),
        Limp::None => None,
    };
    let lead = usize::from(hurt != Some(1));
    let side = SIDES[lead];
    let velocity = Quat::from_rotation_y(-p.yaw) * p.speed.with_y(0.);
    let moving = injury::crawl_blend(1., velocity / 3.);
    let blend = moving * ease((f.prone - 0.60) / 0.40);
    let phase = |i: usize| {
        injury::crawl_step(
            p.stride,
            SIDES[i],
            0.,
            if hurt.is_some() { 0.24 } else { 0.20 },
        )
    };
    let (_, lift) = phase(lead);
    let lift = lift * blend;
    let roll = if hurt.is_some() { side } else { 0. };
    let pelvis = Quat::from_rotation_y(0.10 * roll) * Quat::from_rotation_z(0.16 * roll);
    let sockets = SIDES.map(|s| pelvis * (Vec3::X * s * 0.103));
    let axis = |i: usize| {
        vec3(
            SIDES[i] * if hurt == Some(i) { 0.072 } else { 0.19 },
            0.,
            0.34,
        )
    };
    let lead_axis = axis(lead);
    let hip_height = 0.141 + sockets[lead].y;
    // Transfer the belt over the planted knee instead of stretching
    // either leg. With two sound knees alternate the pulls every half cycle.
    let travel = velocity.normalize_or_zero() * blend;
    let shift = if hurt.is_some() {
        let open = reach(lead_axis, PAD - hip_height)
            + travel * phase(lead).0
            + vec3(side * 0.028, 0.033, 0.) * lift;
        open - reach(open, open.y)
    } else {
        let (along, _) = injury::crawl_step(p.stride * 2., -1., 0., 0.40);
        travel * (along * 0.5)
    };
    let t = ((1.25 - p.height) / 0.57).clamp(0., 1.);
    let weight = f.prone;

    let mut translation = shift * weight;
    f.pelvis = f.pelvis.slerp(pelvis * Quat::from_rotation_x(-0.4), weight);

    let mut legs = [0, 1].map(|i| {
        let side = SIDES[i];
        let lifted = phase(i).1 * blend;
        let free = hurt == Some(i);
        let y = if free { 0.112 } else { PAD + 0.033 * lifted };
        let dy = y - 0.141 - sockets[i].y;
        let track = if free {
            Vec3::ZERO
        } else if hurt.is_none() {
            vec3(side * 0.04, 0., 0.) * lifted
        } else {
            travel * phase(i).0 + Vec3::X * side * 0.028 * lifted
        };
        let rest = reach(axis(i), dy);
        let thigh = reach(rest + track, dy);
        // The inside edge of the boot rests about 104 mm below the ankle.
        // Leave the wounded foot there. Only the sound foot clears the
        // ground on recovery, with the shank following the opening thigh.
        let height = if free { 0.105 } else { 0.104 + 0.042 * lifted };
        let line = if free {
            vec3(side * 0.032, 0., 0.40)
        } else if hurt.is_none() {
            thigh - Vec3::X * side * 0.057
        } else {
            // The stance knee and boot have separate ground contacts.
            // Turning the shin with the sweeping thigh would scrub the
            // boot sideways. Open the toe a little on a moving pull.
            let fixed = if blend == 0. { thigh } else { rest };
            fixed - Vec3::X * side * (0.081 - 0.046 * blend)
        };
        let hip =
            f.chest.translation + sockets[i] * weight + Vec3::X * side * 0.103 * (1. - weight);

        Leg {
            hip,
            knee: hip + thigh,
            line,
            height,
        }
    });
    if t < 1. {
        for (i, leg) in legs.iter_mut().enumerate() {
            f.boots[i] = leg.fold(p, velocity, i, i == lead, hurt == Some(i), t);
        }
        // Keep the belt over the toes until the knee takes the load.
        // The rest of the descent opens the knee towards prone.
        let hip = f.chest.translation.y;
        let over_toes = (0.525 - 0.105 * t - hip) * (1. - ease((t - 0.384) / 0.296));
        translation.y = (PAD - legs[lead].knee.y)
            .min(0.429 - hip)
            .max(over_toes)
            .max(0.);
        for (i, leg) in legs.iter_mut().enumerate() {
            let pad = if hurt == Some(i) { 0.112 } else { PAD };
            leg.rest(SIDES[i], pad - translation.y);
        }
        // After the toe roll the sound knee takes the weight. Let the
        // body pass over the fixed pad before the leg slides out behind.
        // Centre the patch on the shared knee arc. Pulling it further
        // back advances both knees together as the pad releases.
        let load = ease((t - 0.38) / 0.12) * (1. - ease((t - 0.56) / 0.16));
        let plant = vec3(side * 0.26, 0., 0.148);
        let shift = (plant - legs[lead].knee).with_y(0.);
        // Once the elbows arrive, keep the shoulders over the pads as
        // the hips settle. Avoid dragging the upper body after the knee.
        let press = ease((t - 0.56) / 0.22) * (1. - ease((t - 0.78) / 0.22));
        let brace = Vec3::Z * (0.055 * press);
        translation += (shift.clamp_length_max(0.042) * load + brace) * (1. - moving);

        // Fold at the hip as the knee takes the load. Keep the pelvis
        // over the pad and carry the shoulder sockets down with the ribs.
        // Let the elbows bear the pack as the knees start to tuck.
        // Match the rise of the hips with a forward lean until the
        // arms can leave the ground together.
        let reach = ease(t / 0.55) * ((1. - t) / 0.22).min(1.);
        let bend = Quat::from_rotation_x(-0.40 * reach);
        let pivot = f.chest.translation;
        f.chest.rotation = bend * f.chest.rotation;
        f.pelvis *= bend.inverse();
        let shoulder = f.arms.transform_point(vec3(0., 0.446, -0.015));
        f.arms.translation += bend * (shoulder - pivot) - (shoulder - pivot);
    }
    f.chest.translation += translation;
    f.arms.translation += translation;
    for (i, leg) in legs.iter().enumerate() {
        leg.apply(f, i, translation);
    }
}

/// The rifle's pitch in the shared base pose. The drawn neck can hand
/// part of a prone look to the eyes, which rewrites `Figure::look`.
pub fn rifle_pitch(f: &Figure, p: &Pose) -> f32 {
    p.pitch.clamp(-1.1, 1.1) * (1. - 0.6 * f.prone)
}

fn rifle_support(f: &Figure, p: &Pose) -> f32 {
    if f.climbing || f.hold.is_some() || p.rocket {
        return 0.;
    }
    ease((f.reload - 0.90) / 0.10) * (1. - ease((rifle_pitch(f, p).abs() - 0.04) / 0.22))
}

/// Carry the rifle through the drop. The short transition has no time
/// to plant the butt, reverse direction and lift it to the cheek again.
/// Guide the elbows towards their prone bend plane before contact. This
/// keeps the pole from flipping when the floor first meets the IK circle.
pub fn brace_rifle(f: &mut Figure, p: &Pose) {
    if f.prone == 0. || f.prone == 1. {
        return;
    }
    let t = (1.25 - p.height) / 0.57;
    // Leave the grenade hand free even when the rifle is slung.
    let gap = f.hands[1].distance(injury::RIFLE + f.raise + injury::PALM);
    let load = ease((t - 0.20) / 0.51)
        * (1. - ease((t - 0.84) / 0.16))
        * rifle_support(f, p)
        * (1. - ease((gap - 0.02) / 0.05));
    if load <= 0. {
        return;
    }
    let up = f.arms.rotation.inverse() * Vec3::Y;
    let floor = 0.075 - f.arms.translation.y;
    for (i, side) in SIDES.into_iter().enumerate() {
        let wrist = fc_sim::skeleton::wrist(side, f.hands[i], f.hand_rotations()[i]);
        let pole = f.shoulders[i]
            + if i == 0 {
                vec3(0.06, -0.26, -0.28)
            } else {
                vec3(0.15, -0.26, -0.15)
            };
        let hint = f.elbows[i].lerp(pole, load);
        let e = fc_sim::skeleton::elbow(f.shoulders[i], wrist, hint);
        f.elbows[i] = injury::prop_elbow(f.shoulders[i], wrist, e, up, e.dot(up).max(floor));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{PRONE_HEIGHT, Player};

    #[test]
    fn the_sound_knee_plants_as_the_hurt_boot_drags_in_every_direction() {
        for limp in [Limp::Left, Limp::Right] {
            let hurt = usize::from(limp == Limp::Right);
            let good = 1 - hurt;
            for local in [Vec3::NEG_Z, Vec3::Z, Vec3::X, Vec3::NEG_X] {
                let yaw = 0.79;
                let dir = Quat::from_rotation_y(yaw) * local;
                let mut planted = None;
                let mut samples = 0;
                let mut high = 0f32;
                for i in 0..120 {
                    let distance = i as f32 * std::f32::consts::TAU / (120. * 4.8 * 3.);
                    let mut player = Player {
                        yaw,
                        feet: dir * distance,
                        speed: dir * 0.55,
                        stride: distance * 4.8,
                        height: PRONE_HEIGHT,
                        ..default()
                    };
                    player.health.limp = limp;
                    let p = Pose::of(1, &player);
                    let f = super::super::body(&p).figure;
                    let live = super::super::live_body(&player).figure;
                    for j in [good, hurt] {
                        assert!(f.shins[j].end().distance(live.shins[j].end()) < 1e-5);
                        assert!((f.thighs[j].length - LEG).abs() < 1e-5);
                        assert!((f.shins[j].length - LEG).abs() < 1e-5);
                    }
                    assert!(f.shins[hurt].at.translation.y > PAD + 0.02);
                    // The dragged boot lies on its inside edge.
                    let up = f.boot(SIDES[hurt]).inverse() * Vec3::Y;
                    let rest = f.shins[hurt].end().y - clearance(up);
                    assert!((rest - 0.001).abs() < 0.003, "hurt boot {rest}");
                    let knee = f.shins[good].at.translation;
                    high = high.max(knee.y);
                    if (knee.y - PAD).abs() < 1e-5 {
                        let world = player.feet + Quat::from_rotation_y(yaw) * knee;
                        let boot = player.feet + Quat::from_rotation_y(yaw) * f.shins[good].end();
                        let (anchor, foot) = *planted.get_or_insert((world, boot));
                        assert!(boot.distance(foot) < 1e-5);
                        let up = f.boot(SIDES[good]).inverse() * Vec3::Y;
                        assert!((f.shins[good].end().y - clearance(up)).abs() < 0.008);
                        assert!(world.distance(anchor) < 1e-5);
                        samples += 1;
                    }
                }
                assert!(samples >= 28 && high > PAD + 0.03);
            }
        }
    }

    #[test]
    fn both_grips_carry_the_rifle_without_the_stock_hitting_the_floor() {
        use fc_sim::skeleton;
        for limp in [Limp::None, Limp::Left, Limp::Right] {
            let mut last: Option<Figure> = None;

            for k in (0..=120).chain((0..120).rev()) {
                let t = k as f32 / 120.;
                let mut player = Player {
                    height: 1.25 - 0.57 * t,
                    ..default()
                };
                player.health.limp = limp;
                let pose = Pose::of(1, &player);
                let f = super::super::body(&pose).figure;
                let live = super::super::live_body(&player).figure;
                let stock = |f: &Figure| f.arms.transform_point(injury::RIFLE + f.raise + BUTT);
                let pad = stock(&f);
                assert!(pad.distance(stock(&live)) < 1e-4);

                // The butt stays up throughout. Both grips keep the
                // same distance to the receiver as on the live rig.
                assert!(pad.y > 0.29);
                for i in [0, 1] {
                    assert!(
                        f.arms
                            .transform_point(f.hands[i])
                            .distance(live.arms.transform_point(live.hands[i]))
                            < 1e-4
                    );
                }
                for (i, side) in SIDES.into_iter().enumerate() {
                    let elbow = |f: &Figure| f.arms.transform_point(f.elbows[i]);
                    if t >= 0.80 {
                        // The hips have started up, but the elbow pads
                        // should still be close to the floor.
                        assert!(elbow(&f).y < 0.10, "{limp:?} t {t} {:?}", elbow(&f));
                    }
                    let wrist = skeleton::wrist(side, f.hands[i], f.hand_rotations()[i]);
                    let arm = f.elbows[i] - f.shoulders[i];
                    let fore = wrist - f.elbows[i];
                    assert!((arm.length() - skeleton::UPPER_ARM).abs() < 1e-4);
                    assert!((fore.length() - skeleton::FOREARM).abs() < 1e-4);
                    assert!(arm.angle_between(fore).to_degrees() <= 145.);
                    // Keep both arms short of lockout.
                    assert!(wrist.distance(f.shoulders[i]) < 0.55);
                    if let Some(old) = last {
                        assert!(elbow(&old).distance(elbow(&f)) < 0.035);
                    }
                }
                last = Some(f);
            }
        }
    }

    #[test]
    fn the_knee_takes_the_weight_before_the_chest_reaches_the_floor() {
        for limp in [Limp::None, Limp::Left, Limp::Right] {
            let lead = usize::from(limp != Limp::Right);
            let mut last: Option<Figure> = None;
            let mut contact = None;
            for step in (0..=120).chain((0..120).rev()) {
                let t = step as f32 / 120.;
                let mut player = Player {
                    height: 1.25 - 0.57 * t,
                    ..default()
                };
                player.health.limp = limp;
                let p = Pose::of(1, &player);
                let f = super::super::body(&p).figure;
                if (0.50..=0.56).contains(&t) {
                    let pad = f.shins[lead].at.translation;
                    let planted = *contact.get_or_insert(pad);
                    assert!(
                        pad.distance(planted) < 0.001 && (pad.y - PAD).abs() < 0.001,
                        "{limp:?} t {t} pad {pad:?}"
                    );
                    if t <= 0.51 {
                        assert!(f.chest.translation.y > 0.38);
                    }
                }
                for i in [0, 1] {
                    let knee = f.shins[i].at.translation;
                    let angle =
                        (knee - f.thighs[i].at.translation).angle_between(f.shins[i].end() - knee);
                    assert!(angle.to_degrees() <= 140.);
                    assert!((f.thighs[i].length - LEG).abs() < 1e-4);
                    assert!((f.shins[i].length - LEG).abs() < 1e-4);
                    assert!(knee.y >= PAD - 0.001);
                    if let Some(ref previous) = last {
                        assert!(knee.distance(previous.shins[i].at.translation) < 0.04);
                        assert!(f.shins[i].end().distance(previous.shins[i].end()) < 0.05);
                    }
                }
                last = Some(f);
            }
        }
    }

    #[test]
    fn dropping_and_rising_use_the_same_supported_stances() {
        use crate::sim::{KNEEL_HEIGHT, STAND_HEIGHT};
        let dt = crate::net::DT;
        let mut map = crate::sim::Range::default();
        map.block("floor", vec3(0., -0.5, 0.), vec3(40., 1., 40.), 0);
        let mut peak = [0f32; 2];
        for limp in [Limp::None, Limp::Left, Limp::Right] {
            for height in [STAND_HEIGHT, KNEEL_HEIGHT] {
                let mut player = Player {
                    height,
                    ..default()
                };
                player.health.limp = limp;
                let mut last = super::super::body(&Pose::of(1, &player)).figure;
                for down in [true, false] {
                    player.set_prone(down);
                    for _ in 0..150 {
                        player.walk(&map, Vec2::ZERO, !down, dt);
                        let pose = Pose::of(1, &player);
                        let f = super::super::body(&pose).figure;
                        let live = super::super::live_body(&player).figure;
                        let stock =
                            |f: &Figure| f.arms.transform_point(injury::RIFLE + f.raise + BUTT);
                        let butt = stock(&f);
                        assert!(butt.distance(stock(&live)) < 1e-4);
                        assert!(butt.y > 0.29);
                        for (i, s) in SIDES.into_iter().enumerate() {
                            let angles = |f: &Figure| {
                                let k = f.shins[i].at.translation;
                                let e = f.elbows[i];
                                let w =
                                    fc_sim::skeleton::wrist(s, f.hands[i], f.hand_rotations()[i]);
                                assert!((w.distance(e) - fc_sim::skeleton::FOREARM).abs() < 0.0002);
                                [
                                    (k - f.thighs[i].at.translation)
                                        .angle_between(f.shins[i].end() - k),
                                    (e - f.shoulders[i]).angle_between(w - e),
                                ]
                            };
                            let old = angles(&last);
                            let current = angles(&f);
                            for j in 0..2 {
                                let rate = (old[j] - current[j]).abs().to_degrees() / dt;
                                peak[j] = peak[j].max(rate);
                                // A 107 degree change in 190 ms cannot fit the
                                // 400 deg/s target. Guard against the former
                                // 1522/2099 deg/s snap on the current clock.
                                assert!(
                                    rate < [1120., 400.][j],
                                    "{limp:?} {height} {down} {} joint {j} rate {rate}",
                                    pose.height
                                );
                            }
                        }
                        last = f;
                        if player.height == if down { PRONE_HEIGHT } else { KNEEL_HEIGHT } {
                            break;
                        }
                    }
                    assert_eq!(
                        player.height,
                        if down { PRONE_HEIGHT } else { KNEEL_HEIGHT }
                    );
                }
            }
        }
        println!("64 Hz peak knee/elbow {peak:?}");
    }
}
