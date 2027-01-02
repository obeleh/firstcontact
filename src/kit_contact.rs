//! Close each glove on the prop in its own frame. Bone tails run through
//! the centres of padded fingertips, so the contact capsules include the
//! thickness of the glove.
use super::ArmJoint;
use crate::{injury, skeleton::*};
use bevy::prelude::*;
use std::sync::LazyLock;

/// Signed surface gap in the jacket frame. Use the same segment query as
/// the death solver, without constructing bodies or skinning the hands.
fn carrier_gap(a: Vec3, b: Vec3, radius: f32) -> f32 {
    use avian3d::parry::{
        math::Pose, query::details::closest_points_segment_segment_with_locations, shape::Segment,
    };
    let arm = Segment::new(a.into(), b.into());
    super::collapse::chest_capsules().fold(f32::INFINITY, |best, ([p, q], r)| {
        let trunk = Segment::new(p.into(), q.into());
        let (u, v) = closest_points_segment_segment_with_locations(&Pose::IDENTITY, &arm, &trunk);
        let x: Vec3 = arm.point_at(&u).into();
        let y: Vec3 = trunk.point_at(&v).into();
        best.min(x.distance(y) - radius - r)
    })
}

// Only the distal part of the upper arm collides with its own jacket.
// Death physics trims 52% of the sleeve after the first 60 mm.
fn sleeve_start(shoulder: Vec3, elbow: Vec3) -> Vec3 {
    shoulder.lerp(elbow, (0.06 / UPPER_ARM).lerp(1., 0.52))
}

/// The upper arm and forearm meet on a circle about the line of reach.
/// Choose the lower intersection with a plane beside the vest. Blend back
/// to the original pole when releasing the grip or planting a prone elbow.
fn outside_elbow(shoulder: Vec3, wrist: Vec3, hint: Vec3, x: f32, weight: f32) -> Vec3 {
    let axis = (wrist - shoulder).normalize_or(Vec3::NEG_Z);
    let centre = shoulder + axis * (hint - shoulder).dot(axis);
    let side = Vec3::X.reject_from_normalized(axis);
    let across = side.normalize_or(Vec3::X);
    let radius = hint.distance(centre);
    let offset = ((x - centre.x) / side.length().max(0.001)).clamp(-radius, radius);
    let down = axis.cross(across);
    let lower =
        centre + across * offset + down * (radius * radius - offset * offset).max(0.).sqrt();
    elbow(shoulder, wrist, hint.lerp(lower, weight))
}

/// Route the lifting elbow around the front pouches, then tuck it as
/// the eyecups arrive. The 28 mm bow keeps the arm off the plate even
/// when the wrist and the shoulder are both inboard of its edge.
pub(in crate::client) fn glassing(f: &mut injury::Figure, t: f32) {
    let chest = super::Joint::Chest.pose(f);
    let local = |v| chest.rotation.inverse() * (f.arms.transform_point(v) - chest.translation);
    let shoulder = local(f.shoulders[1]);
    let pitch = (chest.rotation.inverse() * f.arms.rotation * Vec3::NEG_Z).y;
    let mut x = 0.279_f32.lerp(0.233, t) + 0.112 * t * (1. - t) + 0.06 * (pitch - 0.35).max(0.) * t;
    let pair = f.hold.unwrap().pair;
    let pivot = pair.transform_point(vec3(0.034, 0., 0.));
    let thumb = super::wrist_thumb(1);
    let mut roll = 0_f32;
    // As the actor looks up, roll the grasp around the barrel instead
    // of bending the wrist sideways. Refit the hinge after each roll:
    // moving the glove also moves the wrist behind it.
    for pass in 0..7 {
        let turn = f.hand_rotations()[1];
        let goal = local(wrist(1., f.hands[1], turn));
        let joint = elbow(shoulder, goal, local(f.elbows[1]));
        let pole = outside_elbow(shoulder, goal, joint, x, 1.);
        f.elbows[1] =
            f.arms.rotation.inverse() * (chest.transform_point(pole) - f.arms.translation);
        if pass == 6 {
            break;
        }
        let gap = carrier_gap(sleeve_start(shoulder, pole), pole, 0.072)
            .min(carrier_gap(pole, goal, 0.058));
        let fore = (goal - pole).normalize();
        let dev = fore
            .dot(chest.rotation.inverse() * f.arms.rotation * turn * thumb)
            .clamp(-1., 1.)
            .asin();
        let out = ((0.005 - gap) * 1.6).max(0.);
        let adjust = ((-dev - 23_f32.to_radians()) * 2.25).clamp(0., (1.25 - roll).max(0.));
        if out + adjust < 0.0001 {
            break;
        }
        x = (x + out).min(0.39);
        roll += adjust;
        let spin = pair.rotation * Quat::from_rotation_z(adjust) * pair.rotation.inverse();
        f.hands[1] = pivot + spin * (f.hands[1] - pivot);
        f.rolls[1] = spin * f.rolls[1];
    }
}

pub(super) fn stock(f: &injury::Figure) -> Vec3 {
    injury::RIFLE + f.raise + vec3(0., -0.079, -0.045)
}

/// Seat the stock above the plate and wrap the loaded sleeve around its
/// outside edge. Move the rifle and both gloves as a unit, then solve both
/// arms from the jacket. The shooting ray belongs to the simulation.
pub(super) fn carry(f: &mut injury::Figure, pitch: f32, relaxed: f32) {
    // Give the original shoulder pivot back to steep vertical shots.
    let level = (1. - pitch.abs() / 0.65).clamp(0., 1.);
    let grip = (1. - injury::reload_phases(f.reload).0)
        * (1. - f.prone)
        * level
        * level
        * (3. - 2. * level);
    if grip <= 0. || f.hold.is_some() || f.climbing {
        return;
    }
    let chest = super::Joint::Chest.pose(f);
    let local = |v| chest.rotation.inverse() * (f.arms.transform_point(v) - chest.translation);
    let mut shoulders = f.shoulders.map(local);
    let elbows = f.elbows.map(local);
    let aim = (f.raise.y / injury::AIM_RAISE.y).clamp(0., 1.);
    let low = (1. - aim) * grip;
    // At low ready angle the fore-end slightly across the body. Keep
    // some gait motion, and give the sights the full turn at aim.
    let stock = stock(f);
    let mut butt = local(stock).lerp(vec3(0.112, 0.529, -0.099), low);
    let q = chest.rotation.inverse() * f.arms.rotation;
    let forward = q * Vec3::NEG_Z;
    // Retain more of this soldier's low-ready depression at rest.
    // The fitted shoulder travels with it, so each bent elbow carries
    // the same guard at a different angle. Fade before the first stride.
    let turn = Quat::from_rotation_y((0.24 + forward.x * 0.81) * low)
        * Quat::from_rotation_x(
            (-0.09 - forward.y * 0.68 - 0.26 * relaxed.clamp(-0.065, 0.065)) * low,
        )
        * q;
    // Follow the rounded lip rather than the highest point of a box.
    // The second projection accounts for a slanted stock.
    let start = butt.y;
    for _ in 0..2 {
        let gap = carrier_gap(butt, butt + turn * Vec3::NEG_Z * 0.855, 0.047);
        butt.y = (butt.y + (0.003 - gap).max(0.)).min(start + 0.035);
    }
    butt.y = start.lerp(butt.y, grip);
    f.arms.rotation = chest.rotation * turn;
    f.arms.translation = chest.transform_point(butt) - f.arms.rotation * stock;

    // Leave room under the clavicle until the plate is below the arm.
    let reach = (1. - aim.powi(3)) * grip;
    // Brace the firing socket at its natural depth under the stock.
    // Pulling it forward here flares the elbow on the way into a fall.
    // The socket can still rise and roll with the walking shoulder.
    shoulders[1].z = shoulders[1].z.lerp(injury::shoulder(1.).z, low);
    let left = &mut shoulders[0];
    left.x = left.x.lerp(-0.215, reach);
    left.z = left
        .z
        .lerp(-0.066 + (left.z + 0.03) * 0.12 - 0.036 * relaxed, reach);
    let to_arm = |p| stock + turn.inverse() * (p - butt);
    f.shoulders = shoulders.map(to_arm);
    let hands = f.hand_rotations();
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        let goal = wrist(side, f.hands[i], hands[i]);
        let wrist = butt + turn * (goal - stock);
        let mut joint = elbow(shoulders[i], wrist, elbows[i]);
        if i == 0 {
            let x = -0.231 + (elbows[i].x + 0.185) * 0.32;
            let pole = outside_elbow(shoulders[i], wrist, joint, x, reach);
            // Check the whole distal sleeve, not just its end. Widen
            // the pole only if the moving jacket still catches it.
            let gap = carrier_gap(sleeve_start(shoulders[i], pole), pole, 0.072)
                .min(carrier_gap(pole, wrist, 0.058));
            let out = ((0.003 - gap) * 1.65).clamp(0., 0.012);
            joint = if out > 0. {
                outside_elbow(shoulders[i], wrist, joint, x - out, reach)
            } else {
                pole
            };
        }
        f.elbows[i] = to_arm(joint);
    }
}

/// Support the loaded upper body at the elbows after breathing and any
/// wound response. Tilt about the pelvis so the hips stay down, both
/// links keep their lengths and neither glove moves on the rifle.
pub(super) fn plant_elbows(f: &mut injury::Figure, root: &Transform, map: &crate::sim::Range) {
    use crate::sim::{MAX_STEP_UP, WALKABLE_NORMAL_Y};
    if f.prone <= 0. || f.climbing {
        return;
    }
    // Allow for the jacket over the elbow, including the sleeve fold.
    const PAD: f32 = 0.068;
    let pivot = f.chest.translation;
    // The projected contact moves as the chest comes up. Re-sample
    // under the new points and refine the small-angle estimate.
    for _ in 0..3 {
        let mut lift = Vec2::ZERO;
        let mut pitch = Vec2::ZERO;
        let mut roll = Vec2::ZERO;
        for (i, joint) in f.elbows.into_iter().enumerate() {
            let at = f.arms.transform_point(joint);
            let arm = at - pivot;
            // Only a forward elbow can support a prone chest.
            if arm.z >= -0.15 {
                continue;
            }
            let top = root.transform_point(at.with_y(0.)) + Vec3::Y * MAX_STEP_UP;
            let Some(hit) = map
                .ray(top, Vec3::NEG_Y, 2. * MAX_STEP_UP)
                .filter(|h| h.normal.y > WALKABLE_NORMAL_Y)
            else {
                continue;
            };
            let floor = (hit.point.y - root.translation.y) / root.scale.y;
            lift[i] = (floor + PAD - at.y).max(0.);
            pitch[i] = -arm.z;
            roll[i] = arm.x;
        }
        if lift.max_element() < 1e-5 {
            break;
        }
        // Each elbow rises by -z * pitch + x * roll. A pitch alone
        // can lift the other elbow clear of its support. Share the
        // correction until one elbow is free or the sockets line up.
        let lever = Mat2::from_cols(pitch, roll);
        let turn = if lever.determinant().abs() > 0.05 {
            (lever.inverse() * lift).y.clamp(-0.1, 0.1)
        } else {
            0.
        };
        let up = ((lift - roll * turn) / pitch.max(Vec2::splat(0.15))).max_element();
        let raise = Quat::from_scaled_axis(vec3(up, 0., turn));
        f.chest.rotation = raise * f.chest.rotation;
        f.arms.translation = pivot + raise * (f.arms.translation - pivot);
        f.arms.rotation = raise * f.arms.rotation;
    }
}

const FIRST: [[usize; 5]; 2] = [
    [
        FINGER1_1_L,
        FINGER2_1_L,
        FINGER3_1_L,
        FINGER4_1_L,
        FINGER5_1_L,
    ],
    [
        FINGER1_1_R,
        FINGER2_1_R,
        FINGER3_1_R,
        FINGER4_1_R,
        FINGER5_1_R,
    ],
];

fn tip(b: &[Transform], first: usize) -> Vec3 {
    let last = first + 2;
    b[last].transform_point(BONES[last].tail - BONES[last].head)
}

// Sample the existing rig once. Each finger rotates about its knuckle
// independently of the others. Applying the offset in the posed hand's
// axes preserves the metacarpal corrections on the actual rifle.
const STEPS: usize = 32;
static PATHS: LazyLock<[[[Vec3; 5]; 2]; STEPS + 1]> = LazyLock::new(|| {
    let mut d = rest_drivers();
    std::array::from_fn(|k| {
        d.fingers = [[k as f32 / STEPS as f32; 5]; 2];
        let b = solve(&d);
        FIRST.map(|bones| bones.map(|j| tip(&b, j) - b[j].translation))
    })
});

#[derive(Clone, Copy)]
struct Capsule(Vec3, Vec3, f32);

impl Capsule {
    fn gap(self, p: Vec3) -> f32 {
        let v = self.1 - self.0;
        let t = (p - self.0).dot(v) / v.length_squared();
        p.distance(self.0 + v * t.clamp(0., 1.)) - self.2
    }

    fn curl(self, tip_at: impl Fn(usize) -> Vec3) -> f32 {
        // Find first contact, not the second crossing when a fingertip
        // has already curled through to the other side. For short fingers
        // keep the nearest point of approach.
        let mut previous = self.gap(tip_at(0));
        let mut best = (previous.abs(), 0);
        for k in 1..=STEPS {
            let gap = self.gap(tip_at(k));
            if previous.is_sign_negative() != gap.is_sign_negative() {
                let t = previous / (previous - gap);
                return ((k - 1) as f32 + t) / STEPS as f32;
            }
            if gap.abs() < best.0 {
                best = (gap.abs(), k);
            }
            previous = gap;
        }
        best.1 as f32 / STEPS as f32
    }
}

// Fore-end, sloping pistol grip and stock throat behind the receiver,
// measured on rifle-charcoal.glb. Leave the firing index on the receiver
// and the support thumb to the final pass in solve_grip.
const GUARD: Capsule = Capsule(vec3(0., -0.076, -0.440), vec3(0., -0.068, -0.605), 0.043);
const GRIP: Capsule = Capsule(vec3(0., -0.112, -0.292), vec3(0., -0.187, -0.271), 0.029);
const THROAT: Capsule = Capsule(vec3(0., -0.074, -0.25), vec3(0., -0.074, -0.21), 0.036);

fn barrel(side: f32) -> Capsule {
    let x = 0.034 * side;
    Capsule(vec3(x, 0., -0.025), vec3(x, 0., -0.125), 0.034)
}

pub(in crate::client) fn fit(
    d: &mut Drivers,
    rifle: Option<Transform>,
    glassing: bool,
    children: &Children,
    parts: &Query<(&ArmJoint, &Transform)>,
) {
    if glassing {
        let mut pair = None;
        let mut draw = 1.;
        for child in children.iter() {
            match parts.get(child) {
                Ok((ArmJoint::Binoculars, at)) => pair = Some(*at),
                Ok((ArmJoint::Transfer(t), _)) => draw = *t,
                _ => {}
            }
        }
        if let Some(pair) = pair {
            close_at(d, d.arms * pair, true, draw);
        }
    } else if let Some(at) = rifle
        && d.rifle.is_some()
    {
        close(
            d,
            d.arms * at * Transform::from_translation(injury::RIFLE),
            false,
        );
    }
}

// The magazine crosses the receiver and later frees itself from the
// hand. Follow the palm's excursion, not the disappearing prop.
fn guard_distance(d: &Drivers, rifle: Quat) -> f32 {
    let palm = injury::PALM - Vec3::Z * 0.008 + rifle.inverse() * (d.held[0] - d.held[1]);
    Capsule(injury::CARRY_SUPPORT, injury::PRONE_SUPPORT, 0.).gap(palm)
}

pub(super) fn prone_grip() -> Quat {
    crate::skeleton::hand_turn(-1., vec3(0.05, 0.56, 0.83), vec3(0.69, 0.58, -0.435))
}

// The prone hand cups the magazine close to the fore-end. The cant
// about the pistol grip separates this from a reach for the guard.
fn prone_exchange(d: &Drivers, rifle: Quat) -> f32 {
    let down = -(d.chest.rotation * Vec3::NEG_Z).y;
    let prone = ((down - 0.6) / 0.18).clamp(0., 1.);
    // Use the roll component of reload_cant so tiny differences near
    // identity don't move the knuckles on a resting rifle.
    let cant = (d.arms.rotation.inverse() * rifle).z.abs();
    prone * (cant / 0.174).min(1.)
}

fn support(d: &Drivers, rifle: Quat) -> [f32; 5] {
    let distance = guard_distance(d, rifle);
    let cup = ((0.36 - distance) / 0.22)
        .clamp(0., 1.)
        .max(prone_exchange(d, rifle));
    let relaxed = injury::glasses_fingers(false)[0];
    let grasp = [0.46, 0.37, 0.44, 0.47, 0.51];
    std::array::from_fn(|j| relaxed[j].lerp(grasp[j], cup))
}

// The sling turns with the receiver. The firing palm turns away
// from it towards the glasses in the pouch, in either direction.
const RELEASE_ARC: f32 = 1.18;
const BARREL_INDEX: f32 = 0.215;
const PISTOL_GRIP: [f32; 5] = [0.535, 0., 0.435, 0.405, 0.385];

fn grip_angle(d: &Drivers, rifle: Quat) -> f32 {
    d.hands[1].angle_between(rifle * grip_rotation(1.))
}

fn close(d: &mut Drivers, prop: Transform, glassing: bool) {
    close_at(d, prop, glassing, 1.);
}

fn close_at(d: &mut Drivers, prop: Transform, glassing: bool, draw: f32) {
    // Approximate the seated curls at both ends while crossing empty
    // space. Blend back to the measured capsule after the hand lands.
    let barrel_curl = [0.469, BARREL_INDEX, 0.334, 0.334, 0.257];
    if glassing {
        // The glove opens on leaving the rifle and closes as the
        // optics clear the pouch. Both directions use the same path,
        // even with the rifle canted during a cancelled reload.
        let t = (draw / super::handling::OPTICS_GRASP).min(1.);
        d.rifle =
            (t < 1. && grip_angle(d, d.arms.rotation) < RELEASE_ARC).then_some(d.arms.rotation);
        // Keep the idle hand relaxed until it actually reaches for
        // the other barrel. Its height changes in the sling frame.
        d.fingers[0] = injury::glasses_fingers(false)[0];
        if t < 1. {
            let start = support(d, d.arms.rotation);
            d.fingers[0] = std::array::from_fn(|j| start[j].lerp(d.fingers[0][j], t));
            d.fingers[1] = std::array::from_fn(|j| PISTOL_GRIP[j].lerp(barrel_curl[j], t));
            return;
        }
    }
    let b = solve(d);
    let inverse = prop.rotation.inverse();
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        let local = |v: Vec3| inverse * (v - prop.translation);
        let held = local(d.held[i]);
        let pair = barrel(side);
        let mut grasp = 1.;
        if glassing && i == 0 && draw < 1. {
            // The off hand only reaches for its barrel during the lift.
            continue;
        }
        if glassing {
            // Uncurl before passing the objective bell. Waiting for the
            // palm to touch first carries the hooked index through it.
            let gap = pair.gap(held);
            let open = ((0.22 - gap) / 0.08).clamp(0., 1.);
            d.fingers[i][0] = d.fingers[i][0].lerp(0.20, open);
            for curl in &mut d.fingers[i][1..] {
                *curl = curl.lerp(0.09, open);
            }
            grasp = ((0.038 - gap) / 0.021).clamp(0., 1.);
            if grasp == 0. {
                continue;
            }
        } else if i == 0 {
            d.fingers[0] = support(d, prop.rotation);
            continue;
        }
        let turn = inverse * d.hands[i];
        for (finger, base) in FIRST[i].into_iter().enumerate() {
            let surface = match (glassing, i, finger) {
                // Stagger the pads along the taper. The middle finger
                // reaches around farther than the ring and little fingers.
                (true, ..) => {
                    let ridge = [-0.002, -0.0005, 0.0013, 0.0028, 0.0028][finger];
                    Capsule(pair.0, pair.1, pair.2 + ridge)
                }
                (_, 1, 1) => continue,
                (_, 1, 0) => THROAT,
                _ => GRIP,
            };
            let at = local(b[base].translation);
            let contact = surface.curl(|k| at + turn * PATHS[k][i][finger]);
            d.fingers[i][finger] = d.fingers[i][finger].lerp(contact, grasp);
        }
    }
}

// Wrap each phalanx around the ribbed guard, preserving its bind length.
// The thumb opposes the other digits and runs forward along the near side.
pub(in crate::client) fn solve_grip(d: &Drivers) -> [Transform; BONES.len()] {
    let mut b = solve(&Drivers { rifle: None, ..*d });
    let Some(rifle) = d.rifle else { return b };
    // Keep the index outside the trigger guard. Share the curve
    // between both hinges instead of lifting a straight finger at the base.
    let index = FIRST[1][1];
    // A curled index has left the trigger even if the slung rifle
    // has not yet finished turning away from the palm.
    let t = (grip_angle(d, rifle) / RELEASE_ARC)
        .max(d.fingers[1][1] / BARREL_INDEX)
        .min(1.);
    let palm = d.hands[1] * grip_rotation(1.).inverse();
    let mut at = b[index].translation + palm * vec3(0.007, 0.007, 0.004) * (1. - t);
    for (j, slope) in [vec2(0.145, 0.14), vec2(0.045, 0.045), vec2(-0.05, -0.085)]
        .into_iter()
        .enumerate()
    {
        let bone = index + j;
        let rest = BONES[bone].tail - BONES[bone].head;
        let along = palm * slope.extend(-1.).normalize();
        let rotation = Quat::from_rotation_arc(d.hands[1] * rest.normalize(), along) * d.hands[1];
        let rotation = rotation.slerp(b[bone].rotation, t);
        b[bone] = Transform::from_translation(at).with_rotation(rotation);
        at += rotation * rest;
    }
    // Relax each phalanx from the wrapped pose over the whole reach.
    let distance = guard_distance(d, rifle);
    let load = prone_exchange(d, rifle);
    let grip = (1. - distance / 0.12).clamp(0., 1.) * (1. - t);
    let contact = grip * (1. - load);
    let carry = (load * 5.).min(1.);
    let grip = grip.lerp(1., carry);
    if grip > 0. {
        let origin = d.held[1] - rifle * (injury::PALM - Vec3::Z * 0.008);
        let tilt = (GUARD.1 - GUARD.0).normalize();
        let up = Vec3::X.cross(tilt);
        // Transfer the curl to a palm-local frame early in the
        // cant. The bases leave the guard, but the fingertips keep
        // wrapping around the ribs of the narrower magazine.
        let wrap = if carry > 0. {
            rifle.slerp(d.hands[0] * prone_grip().inverse(), carry)
        } else {
            rifle
        };
        let frame = wrap * Quat::from_mat3(&Mat3::from_cols(Vec3::X, up, -tilt));
        for (finger, first) in FIRST[0].into_iter().enumerate() {
            // The broad middle pad sits a little higher and farther
            // around the guard. Leave space behind it for the pinky.
            let z = [-0.467, -0.526, -0.503, -0.481, -0.459][finger];
            let center = origin + rifle * (GUARD.0 + tilt * ((z - GUARD.0.z) / tilt.z));
            let mut angle: f32 = [-1.11, 0.15, 0.22, 0.21, 0.19][finger];
            let point = |theta: f32, along: f32| {
                center + frame * vec3(GUARD.2 * theta.sin(), -GUARD.2 * theta.cos(), along)
            };
            let mut along = 0.;
            let mut at = b[first].translation.lerp(point(angle, along), contact);
            for j in 0..3 {
                let bone = first + j;
                let rest = BONES[bone].tail - BONES[bone].head;
                let length = rest.length();
                let forward = if finger == 0 {
                    // Run along the web, then hook the thumb pad back
                    // around the ribs rather than flattening the tip.
                    [0.99, 0.89, 0.655][j]
                } else {
                    [0., 0.08, -0.025, -0.075, -0.14][finger]
                };
                let step = length * forward;
                let chord = (length * length - step * step).sqrt();
                let next =
                    angle + if finger == 0 { -2. } else { 2. } * (chord / (2. * GUARD.2)).asin();
                let dir = (point(next, along - step) - point(angle, along)).normalize();
                let old = b[bone].rotation;
                let wrapped = Quat::from_rotation_arc(old * rest.normalize(), dir) * old;
                let rot = old.slerp(wrapped, grip);
                b[bone] = Transform::from_translation(at).with_rotation(rot);
                at += rot * rest;
                angle = next;
                along -= step;
            }
        }
    }
    b
}

pub(super) fn grenade_grip(d: &mut Drivers, draw: f32, through: f32) {
    let rifle = d.arms.rotation;
    d.rifle = (draw < 1. && grip_angle(d, rifle) < RELEASE_ARC).then_some(rifle);
    let start = [support(d, rifle), PISTOL_GRIP];
    let end = [
        [0.4, super::actions::HOOK, 0.32, 0.43, 0.48],
        [0.55, 0.65, 0.75, 0.8, 0.85],
    ];
    d.fingers = std::array::from_fn(|i| std::array::from_fn(|j| start[i][j].lerp(end[i][j], draw)));
    super::actions::throw_fingers(through, d);
}

/// A live weapon and the progress of the drawn sight lift. Keep this out
/// of the shared skeleton and rewind, which also solve falls and stowed kit.
#[derive(Clone, Copy)]
pub(in crate::client) enum Grip {
    Rifle,
    Pistol,
    Launcher(f32),
}

impl Grip {
    pub(super) fn live(pose: &crate::net::Pose, handling: super::Handling) -> Option<(Self, f32)> {
        let gun = if pose.rocket {
            Self::Launcher(pose.reload)
        } else if pose.pistol {
            Self::Pistol
        } else if handling.at_rifle() && handling.item == super::Item::Rifle {
            Self::Rifle
        } else {
            return None;
        };
        Some((gun, handling.sights))
    }
}

/// Bend the three links towards a pad contact. Work backwards from the
/// surface for the knuckle location, then forwards through the blend so
/// even the moving finger has the original bone lengths.
fn seat_digit(
    b: &mut [Transform],
    first: usize,
    frame: Quat,
    pad: Vec3,
    directions: [Vec3; 3],
    weight: f32,
) {
    let hand = b[BONES[first].parent.unwrap()].rotation;
    let mut start = pad;
    let links = std::array::from_fn::<_, 3, _>(|j| {
        let bone = &BONES[first + j];
        let rest = bone.tail - bone.head;
        let dir = frame * directions[j].normalize();
        start -= dir * rest.length();
        let turn = Quat::from_rotation_arc(hand * rest.normalize(), dir) * hand;
        (rest, turn)
    });
    let mut at = b[first].translation.lerp(start, weight);
    for (j, (rest, turn)) in links.into_iter().enumerate() {
        let link = &mut b[first + j];
        link.translation = at;
        link.rotation = link.rotation.slerp(turn, weight);
        at += link.rotation * rest;
    }
}

/// Grip centre to the palm pad. The upright weapons have no stock to
/// clear, so the heel sits closer to the back strap than on the rifle.
pub(in crate::client) const UPRIGHT_PALM: Vec3 = vec3(0.023, -0.026, 0.);

pub(in crate::client) fn upright(side: f32) -> Quat {
    hand_turn(
        side,
        vec3(-side * 0.76, -0.06, 0.65),
        vec3(-side * 0.57, 0.55, -0.61),
    )
}

pub(in crate::client) fn brace(f: &mut injury::Figure) {
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        let w = wrist(side, f.hands[i], f.hand_rotations()[i]);
        let s = f.shoulders[i];
        f.elbows[i] = elbow(s, w, s + vec3(side * 0.22, -0.20, 0.04));
    }
}

// Cross the front strap with the middle links, then hook the pads onto
// the opposite cheek. The little finger ends closer to the front edge.
fn strap(b: &mut [Transform], frame: Quat, origin: Vec3, side: f32, top: f32, weight: f32) {
    let bases = FIRST[usize::from(side > 0.)];
    for (j, &first) in bases.iter().enumerate().skip(if side > 0. { 2 } else { 1 }) {
        let height = top - 0.019 * (j - 1) as f32;
        let rake = -0.16 * height;
        let depth = [-0.010, -0.004, 0.001, -0.002, -0.012][j];
        seat_digit(
            b,
            first,
            frame,
            origin + frame * vec3(-side * 0.024, height, depth + rake),
            [
                vec3(-side * 0.54, -0.12, -0.84),
                vec3(-side, 0., 0.),
                vec3(-side * 0.31, 0., 0.95),
            ],
            weight,
        );
    }
    seat_digit(
        b,
        bases[0],
        frame,
        origin + frame * vec3(-side * 0.026, top + 0.014, -0.009),
        [
            vec3(-side * 0.8, 0.40, 0.45),
            vec3(-side, 0.26, 0.),
            vec3(-side * 0.22, 0., -1.),
        ],
        weight,
    );
}

// Match the M18 view glove: the left thumb points forward below the
// firing thumb. Four pads cross the *outside* of the right fist.
fn pistol_wrap(b: &mut [Transform], frame: Quat, origin: Vec3, weight: f32) {
    seat_digit(
        b,
        FINGER1_1_L,
        frame,
        origin + frame * vec3(-0.041, 0.001, -0.058),
        [
            vec3(0.55, 0.58, -0.6),
            vec3(0.32, 0.25, -0.91),
            vec3(0.08, 0., -1.),
        ],
        weight,
    );
    for (j, &first) in FIRST[0][1..].iter().enumerate() {
        let pad = vec3(
            [0.030, 0.039, 0.033, 0.016][j],
            -0.021 - j as f32 * 0.019,
            [-0.042, -0.041, -0.038, -0.036][j],
        );
        seat_digit(
            b,
            first,
            frame,
            origin + frame * pad,
            [vec3(0.88, -0.18, -0.45), Vec3::X, vec3(0.90, 0., 0.44)],
            weight,
        );
    }
}

pub(in crate::client) fn solve_live(
    d: &mut Drivers,
    grip: Option<(Grip, f32)>,
) -> [Transform; BONES.len()] {
    if matches!(grip, Some((Grip::Launcher(_), _))) {
        // A launcher passes the hidden rifle magazine on the way back.
        // Blend the vertical wrap into a shallow cup for the wider case,
        // never into the proximity-driven rifle reload fingers.
        d.fingers[0] = [0.42, 0.25, 0.30, 0.32, 0.27];
    }
    let mut b = solve_grip(d);
    if let Some(grip) = grip {
        weapon_fingers(d, &mut b, grip);
    }
    b
}

fn weapon_fingers(d: &Drivers, b: &mut [Transform], (gun, sights): (Grip, f32)) {
    // All coordinates relative to the grip centre. The pad centre sits
    // one glove thickness ahead of the curved trigger face.
    let (frame, offset, trigger) = match gun {
        Grip::Rifle => {
            let Some(turn) = d.rifle else { return };
            (
                turn,
                injury::PALM - injury::GRIP - Vec3::Z * 0.008,
                vec3(-0.006, 0.011, -0.066),
            )
        }
        Grip::Pistol => (
            d.arms.rotation,
            crate::client::pistol::FIRING_PAD,
            vec3(-0.006, 0.012, -0.062),
        ),
        Grip::Launcher(left) => (
            d.arms.rotation * crate::client::rocket_launcher::worn_pose(left).rotation,
            UPRIGHT_PALM,
            vec3(-0.006, 0.025, -0.062),
        ),
    };
    let origin = d.held[1] - frame * offset;
    if matches!(gun, Grip::Pistol) {
        strap(b, frame, origin, 1., 0., 1.);
        let rest = origin + frame * crate::client::pistol::WRAP_PAD;
        let wrap = (1. - d.held[0].distance(rest) / 0.070).clamp(0., 1.);
        pistol_wrap(b, frame, origin, wrap);
    }
    if let Grip::Launcher(left) = gun {
        strap(b, frame, origin, 1., 0.014, 1.);
        // Open in the palm frame so a departing hand cannot stretch
        // back towards the handle as the tube turns across the chest.
        let support = d.hands[0] * upright(-1.).inverse();
        strap(
            b,
            support,
            d.held[0] - support * UPRIGHT_PALM.with_x(-UPRIGHT_PALM.x),
            -1.,
            0.026,
            1. - crate::client::rocket_launcher::off_grip(left),
        );
    }
    let index = FIRST[1][1];
    if !matches!(gun, Grip::Rifle) {
        // Rest against the receiver, clear of the guard.
        seat_digit(
            b,
            index,
            frame,
            origin + frame * vec3(0.032, trigger.y + 0.027, -0.100),
            [
                vec3(0.04, 0.33, -1.),
                vec3(-0.10, 0.08, -1.),
                vec3(-0.14, 0., -1.),
            ],
            1.,
        );
    }
    // Start straightening the index as soon as the reload starts.
    // Waiting for the sight lift to fade stacks the finger turn on
    // the fastest part of the swing. Reverse the limit on return.
    let (hook, curl) = if let Grip::Launcher(left) = gun {
        let travel = left.min(crate::sim::rocket::RELOAD_SECONDS - left);
        (-0.72, sights.min((1. - travel / 0.4).max(0.)))
    } else {
        (0.06, sights)
    };
    seat_digit(
        b,
        index,
        frame,
        origin + frame * trigger,
        [
            vec3(0.10, -0.33, -1.),
            vec3(-0.76, -0.15, -0.65),
            vec3(-1., 0., hook),
        ],
        curl,
    );
}

// A small change of palm position can uncurl an entire finger. Budget
// the solved phalanges, both relative to their parent and in the body.
pub(super) fn finger_seconds(
    a: &injury::Figure,
    from: super::Handling,
    b: &injury::Figure,
    to: super::Handling,
) -> f32 {
    let grip = |f: &injury::Figure, h: super::Handling| {
        if h.item == super::Item::Grenade && h.draw > 0. {
            let mut d = f.drivers();
            grenade_grip(&mut d, h.draw, h.through);
            solve_grip(&d)
        } else {
            action_grip(f, h.draw)
        }
    };
    let a = grip(a, from);
    let b = grip(b, to);
    let mut angle = 0f32;
    for (hand, bases) in [WRIST_L, WRIST_R].into_iter().zip(FIRST) {
        for base in bases {
            let mut parent = hand;
            for j in base..base + 3 {
                let relative =
                    |bones: &[Transform]| bones[parent].rotation.inverse() * bones[j].rotation;
                angle = angle
                    .max(a[j].rotation.angle_between(b[j].rotation))
                    .max(relative(&a).angle_between(relative(&b)));
                parent = j;
            }
        }
    }
    angle / 6.4
}

fn action_grip(f: &injury::Figure, draw: f32) -> [Transform; BONES.len()] {
    let mut d = f.drivers();
    if let Some(h) = f.hold {
        d.fingers = injury::glasses_fingers(f.hands[0].y > 0.);
        close_at(&mut d, f.arms * h.pair, true, draw);
    } else {
        close(
            &mut d,
            f.arms * ArmJoint::Rifle.pose(f) * Transform::from_translation(injury::RIFLE),
            false,
        );
    }
    solve_grip(&d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::injury::{Figure, Rig};

    #[test]
    fn optics_stay_in_the_turning_glove_until_stowed() {
        use super::super::{AimSpring, Handling, Item, handling::OPTICS_GRASP};
        let p = crate::net::Pose::of(1, &crate::sim::Player::default());
        let mut worst = 0_f32;
        for i in 0..=50 {
            let draw = OPTICS_GRASP.lerp(1., i as f32 / 50.);
            let f = Handling {
                item: Item::Glasses,
                draw,
                ..default()
            }
            .pose(
                &p,
                fc_sim::character_profile::standard().gait,
                &AimSpring::default(),
                0.,
                None,
            );
            let pair = f.arms * f.hold.unwrap().pair;
            let bones = action_grip(&f, draw);
            for j in FIRST[1] {
                let p = pair.rotation.inverse() * (tip(&bones, j) - pair.translation);
                let gap = barrel(1.).gap(p);
                worst = worst.max(gap.abs());
            }
        }
        println!("Seated glove worst gap {:.2} mm", worst * 1000.);
        assert!(worst < 0.003);
    }

    #[test]
    fn launcher_support_pads_wrap_the_far_cheek_of_the_raked_handle() {
        use crate::client::rocket_launcher;
        for aim in [0., 0.5, 1.] {
            let mut f = Figure::with_aim(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0., aim);
            rocket_launcher::hold(&mut f, default());
            super::super::collapse::tests::check_action(&f);
            let d = Drivers {
                rifle: None,
                ..f.drivers()
            };
            let mut b = solve_grip(&d);
            weapon_fingers(&d, &mut b, (Grip::Launcher(0.), aim));
            let gun = f.arms * rocket_launcher::worn_pose(0.);
            let grip = gun.transform_point(vec3(0., -0.115, -0.4));
            for base in &FIRST[0][1..] {
                let p = gun.rotation.inverse() * (tip(&b, *base) - grip);
                // 15 mm half width, 9 mm of glove, 16% back rake.
                assert!(
                    (p.x - 0.024).abs() < 0.003 && (p.z + 0.16 * p.y).abs() < 0.016,
                    "{p}"
                );
                assert!((-0.049..0.045).contains(&p.y));
            }
        }
    }

    #[test]
    fn pistol_wrap_separates_the_gloves_through_the_lift() {
        use avian3d::parry::{
            math::Pose, query::details::closest_points_segment_segment_with_locations,
            shape::Segment,
        };
        let mut closest = f32::INFINITY;
        let mut deviation = 0f32;
        for step in 0..=20 {
            let aim = step as f32 / 20.;
            let mut f = Figure::with_aim(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0., aim);
            crate::client::pistol::hold(&mut f);
            super::super::collapse::tests::check_action(&f);
            let d = Drivers {
                rifle: None,
                ..f.drivers()
            };
            let mut b = solve_grip(&d);
            weapon_fingers(&d, &mut b, (Grip::Pistol, aim));
            for (i, (elbow, wrist)) in [(LOWERARM01_L, WRIST_L), (LOWERARM01_R, WRIST_R)]
                .into_iter()
                .enumerate()
            {
                let fore = (b[wrist].translation - b[elbow].translation).normalize();
                let thumb = b[wrist].rotation * super::super::wrist_thumb(i);
                deviation = deviation.max(fore.dot(thumb).asin().abs().to_degrees());
            }
            let local = |v| f.arms.rotation.inverse() * v;
            let thumbs = local(tip(&b, FINGER1_1_L) - tip(&b, FINGER1_1_R));
            assert!(thumbs.y < -0.010 && thumbs.z < -0.035);
            for (left, right) in FIRST[0][1..].iter().zip(&FIRST[1][2..]) {
                assert!(local(b[*left + 1].translation - b[*right + 1].translation).z < -0.015);
            }
            let link = |j: usize| {
                Segment::new(
                    b[j].translation.into(),
                    b[j].transform_point(BONES[j].tail - BONES[j].head).into(),
                )
            };
            for l in FINGER1_1_L..=FINGER5_3_L {
                for r in FINGER1_1_R..=FINGER5_3_R {
                    let (a, b) = (link(l), link(r));
                    let (u, v) =
                        closest_points_segment_segment_with_locations(&Pose::IDENTITY, &a, &b);
                    let x: Vec3 = a.point_at(&u).into();
                    let y: Vec3 = b.point_at(&v).into();
                    closest = closest.min(x.distance(y));
                }
            }
        }
        println!("M18 closest digit centres {closest:.4} m, peak deviation {deviation:.2} deg");
        // Allow room for the padded glove surface on both sides.
        assert!(closest >= 0.022 && deviation < 25.);
    }

    #[test]
    fn index_enters_the_guard_with_the_sights_and_returns_to_the_receiver() {
        use crate::client::{pistol, rocket_launcher};
        for gun in [Grip::Rifle, Grip::Pistol, Grip::Launcher(0.)] {
            let mut last: Option<[Transform; BONES.len()]> = None;
            let mut peak = 0f32;
            for step in (0..=24).chain((0..24).rev()) {
                let t = step as f32 / 24.;
                let mut f = Figure::with_aim(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0., t);
                let (prop, trigger) = match gun {
                    Grip::Rifle => {
                        super::super::AimSpring::default().pose(&mut f, 0.);
                        (
                            ArmJoint::Rifle.pose(&f) * Transform::from_translation(injury::RIFLE),
                            vec3(0., -0.123, -0.339),
                        )
                    }
                    Grip::Pistol => {
                        pistol::hold(&mut f);
                        (
                            Transform::from_translation(injury::RIFLE + f.raise),
                            vec3(0., -0.062, -0.472),
                        )
                    }
                    Grip::Launcher(_) => {
                        rocket_launcher::hold(&mut f, default());
                        (rocket_launcher::worn_pose(0.), vec3(0., -0.090, -0.250))
                    }
                };
                let prop = f.arms * prop;
                let mut d = f.drivers();
                if !matches!(gun, Grip::Rifle) {
                    d.rifle = None;
                }
                let mut b = solve_grip(&d);
                let support = tip(&b, FINGER3_1_L);
                weapon_fingers(&d, &mut b, (gun, t));
                if matches!(gun, Grip::Rifle) {
                    assert_eq!(tip(&b, FINGER3_1_L), support);
                }
                let pad = prop.rotation.inverse() * (tip(&b, FINGER2_1_R) - prop.translation);
                let delta = pad - trigger;
                if step == 0 {
                    assert!(delta.x > 0.025 && delta.y > 0.017, "{delta}");
                } else if step == 24 {
                    assert!(
                        delta.xy().length() < 0.010 && (-0.014..-0.007).contains(&delta.z),
                        "{delta}"
                    );
                }
                if let Some(prev) = last {
                    for i in FINGER2_1_R..=FINGER2_3_R {
                        peak = peak.max(
                            prev[i].rotation.angle_between(b[i].rotation).to_degrees() * 24. * 2.8,
                        );
                    }
                }
                last = Some(b);
            }
            println!("Index peak {peak:.1} deg/s");
            assert!(peak < 400.);
        }
    }

    #[test]
    fn fingers_follow_the_magazine_without_a_release_snap() {
        check_fingers(false);
    }

    #[test]
    fn fingers_follow_a_cancelled_reload_onto_and_off_the_sling() {
        check_fingers(true);
    }

    fn check_fingers(switch: bool) {
        use super::super::{AimSpring, Handling, Item, Request};
        use crate::{net::Pose, sim::Player};
        let dt = 1. / 30.;
        let mut stage = Handling::default();
        let p = Pose::of(1, &Player::default());
        let mut prev = None;
        let mut worst = 0f32;
        let mut reached = 0f32;
        let mut drawn = 0f32;
        for i in 0..110 {
            let request = Request {
                item: if switch && (20..45).contains(&i) {
                    Item::Glasses
                } else {
                    Item::Rifle
                },
                reload: if switch && i >= 20 {
                    0.
                } else {
                    (crate::sim::RELOAD_SECONDS - i as f32 * dt).max(0.)
                },
                ..default()
            };
            let f = stage.advance_at(
                request,
                i as f64 * (dt / crate::sim::DT) as f64,
                dt,
                |stage| {
                    stage.pose(
                        &p,
                        fc_sim::character_profile::standard().gait,
                        &AimSpring::default(),
                        0.,
                        None,
                    )
                },
            );
            reached = reached.max(stage.reload);
            drawn = drawn.max(stage.draw);
            stage.finish();
            let b = action_grip(&f, stage.draw);
            let current = [b, crate::skeleton::local(&b)];
            if let Some(old) = prev.replace(current) {
                for (a, b) in old.iter().zip(&current) {
                    for first in FIRST.into_iter().flatten() {
                        for k in first..first + 3 {
                            let speed =
                                a[k].rotation.angle_between(b[k].rotation).to_degrees() / dt;
                            worst = worst.max(speed);
                        }
                    }
                }
            }
        }
        println!("peak digit speed {worst:.1} deg/s");
        assert!(reached > 0.95 && stage.at_rifle(), "{stage:?}");
        if switch {
            assert!(drawn > 0.62, "glove did not reach the pouch: {drawn}");
        }
        assert!(worst < 400., "{worst}");
    }

    #[test]
    fn loaded_shoulder_does_not_whip_the_forearm_on_restart() {
        let phase = 1.854;
        let mut worst = 0f32;
        for i in 0..32 {
            let at = |speed: f32| {
                let mut f = Figure::new(
                    &Rig::new(1.75, 0., 0.),
                    i as f32 * std::f32::consts::TAU / 32.,
                    Vec3::NEG_Z * speed,
                    0.,
                );
                f.habit(phase, 1. - speed / 2.);
                super::super::AimSpring::default().pose_with(&mut f, 0., Some((phase, speed)));
                solve(&f.drivers())[LOWERARM01_R].rotation
            };
            let rest = at(0.);
            let start = at(0.75);
            worst = worst.max(rest.angle_between(start).to_degrees() * 30.);
        }
        assert!(worst <= 400., "{worst} deg/s");
    }

    #[test]
    fn binocular_lift_clears_the_carrier_before_handoff() {
        use super::super::{Breath, Joint, collapse};
        use crate::injury::Region;
        let mut map = crate::sim::Range::default();
        map.block("floor", vec3(0., -0.1, 0.), vec3(40., 0.2, 40.), 0);
        let mut worst = 0f32;
        let mut gap = f32::INFINITY;
        for frame in 0..=64 {
            let t = frame as f32 / 64.;
            let mut f = crate::client::binoculars::local(&default(), t);
            let seed = 0.618;
            let mut breath = Breath::new(seed);
            breath.advance(5. + t, injury::IdleProfile::of(seed).breath_hz, 0.);
            breath.apply(&mut f, 5. + t, seed);
            let d = f.drivers();
            let b = solve_grip(&d);
            let chest = Joint::Chest.pose(&f);
            let local =
                |i: usize| chest.rotation.inverse() * (b[i].translation - chest.translation);
            let [s, e, w] = [UPPERARM01_R, LOWERARM01_R, WRIST_R].map(local);
            // Include the solver's three millimetres of contact skin.
            let sleeve = carrier_gap(sleeve_start(s, e), e, 0.072) - 0.003;
            let forearm = carrier_gap(e, w, 0.058) - 0.003;
            gap = gap.min(sleeve).min(forearm);
            let mut motion = collapse::History::default();
            motion.sample(&f, 0., 1. / 60.);
            let mut fall =
                collapse::Collapse::new(Some(Region::Chest), Vec3::ZERO, 0.).from_live(&mut motion);
            let root = fall.advance(&map, Transform::IDENTITY, 0.);
            let mut after = d;
            fall.release_hands(&mut after);
            let fitted = solve(&after);
            let shift = |i: usize| {
                b[i].translation
                    .distance(root.transform_point(fitted[i].translation))
            };
            let correction = shift(LOWERARM01_R);
            let thumb =
                chest.rotation.inverse() * b[WRIST_R].rotation * super::super::wrist_thumb(1);
            let deviation = (w - e).normalize().dot(thumb).asin().to_degrees();
            assert!(deviation.abs() <= 25., "lift {t}: {deviation} degrees");
            assert!(shift(WRIST_R) <= 0.010, "lift {t}: wrist moved at handoff");
            worst = worst.max(correction);
        }
        println!("Binocular lift minimum gap {gap:.6} m, peak right elbow correction {worst:.6} m");
        assert!(gap >= 0. && worst <= 0.010);
    }

    #[test]
    fn carry_clears_the_carrier_before_the_first_physics_tick() {
        use super::super::{AimSpring, Joint, collapse};
        use crate::injury::Region;
        let mut map = crate::sim::Range::default();
        map.block("floor", vec3(0., -0.1, 0.), vec3(40., 0.2, 40.), 0);
        for (height, pace) in [
            (1.75, 0.),
            (1.25, 0.),
            (1.75, 1.4),
            (1.75, 3.5),
            (1.75, 4.5),
        ] {
            let velocity = Vec3::NEG_Z * pace;
            let rig = Rig::new(height, 0., 0.);
            let mut min = f32::INFINITY;
            let mut worst = [0f32; 2];
            for k in 0..32 {
                let phase = (k % 7) as f32 * 0.618;
                let stride = std::f32::consts::TAU * k as f32 / 32.;
                let mut f = Figure::new(&rig, stride, velocity, 0.);
                f.habit(phase, 1. - pace / 2.);
                AimSpring::default().pose_with(&mut f, 0., Some((phase, pace)));
                let mut clock = super::super::Breath::new(phase);
                let t = k as f32 * 0.1;
                clock.advance(t, injury::IdleProfile::of(phase).breath_hz, pace);
                clock.apply(&mut f, t, phase);
                collapse::tests::check_action(&f);
                let d = f.drivers();
                let b = solve_grip(&d);
                let chest = Joint::Chest.pose(&f);
                let local = |p| chest.rotation.inverse() * (p - chest.translation);
                let [shoulder, elbow, wrist] =
                    [UPPERARM01_L, LOWERARM01_L, WRIST_L].map(|i| local(b[i].translation));
                let gun = f.arms * ArmJoint::Rifle.pose(&f);
                let rifle = |v| local(gun.transform_point(injury::RIFLE + v));
                let hand = |i| local(tip(&b, FIRST[0][i]));
                // As in the rigid solver the socket shares the trunk. Test
                // the distal sleeve, whole forearm, palm, pads and rifle.
                for (a, z, radius) in [
                    (sleeve_start(shoulder, elbow), elbow, 0.072),
                    (elbow, wrist, 0.058),
                    (
                        local(b[WRIST_L].transform_point(forearm(-1.) * 0.03)),
                        wrist.lerp(hand(2), 0.78),
                        0.049,
                    ),
                    (hand(1), hand(4), 0.025),
                    (hand(0), hand(2), 0.018),
                    (
                        rifle(vec3(0., -0.079, -0.045)),
                        rifle(vec3(0., -0.079, -0.90)),
                        0.047,
                    ),
                    (
                        rifle(vec3(0., -0.21, -0.40)),
                        rifle(vec3(0., 0.005, -0.36)),
                        0.043,
                    ),
                ] {
                    let gap = carrier_gap(a, z, radius);
                    assert!(
                        gap >= 0.,
                        "{height} m, {pace} m/s, {k}: {a} to {z}, gap {gap}"
                    );
                    min = min.min(gap);
                }
                if height == 1.75 && pace == 0. {
                    let mut motion = collapse::History::default();
                    motion.sample(&f, 0., 1. / 60.);
                    let mut fall = collapse::Collapse::new(Some(Region::Chest), velocity, 0.)
                        .from_live(&mut motion);
                    let root = fall.advance(&map, Transform::IDENTITY, 0.);
                    let mut after = d;
                    fall.release_hands(&mut after);
                    let fitted = solve(&after);
                    for (peak, i) in worst.iter_mut().zip([LOWERARM01_L, WRIST_L]) {
                        let shift = b[i]
                            .translation
                            .distance(root.transform_point(fitted[i].translation));
                        *peak = peak.max(shift);
                        assert!(shift <= 0.010, "frame zero moved joint {i} by {shift} m");
                    }
                }
            }
            println!("{height} m, {pace} m/s: minimum gap {min:.5} m");
            if pace == 0. && height == 1.75 {
                println!("Standing elbow and wrist handoff {worst:.5?} m");
            }
        }
    }

    // Signed clearance of all three finger bones against one capsule.
    fn clearance(
        b: &[Transform],
        base: usize,
        local: impl Fn(Vec3) -> Vec3,
        shape: Capsule,
    ) -> f32 {
        let mut start = local(b[base].translation);
        let mut min = f32::INFINITY;
        for end in [
            local(b[base + 1].translation),
            local(b[base + 2].translation),
            local(tip(b, base)),
        ] {
            for step in 0..=10 {
                min = min.min(shape.gap(start.lerp(end, step as f32 / 10.)));
            }
            start = end;
        }
        min
    }

    #[test]
    fn moving_gloves_clear_the_binocular_barrels() {
        let player = crate::sim::Player {
            slot: crate::sim::WeaponSlot::Binoculars,
            ..default()
        };
        let mut closest = f32::INFINITY;
        for frame in 0..=100 {
            let f = crate::client::binoculars::local(&player, frame as f32 / 100.);
            let pair = f.arms * f.hold.unwrap().pair;
            let mut d = f.drivers();
            close(&mut d, pair, true);
            let bones = solve(&d);
            let local = |v: Vec3| pair.rotation.inverse() * (v - pair.translation);
            for base in FIRST.into_iter().flatten() {
                for side in [-1., 1.] {
                    closest = closest.min(clearance(&bones, base, local, barrel(side)));
                }
            }
        }
        // The soft pad extends 8 mm beyond the hard barrel.
        println!(
            "Closest finger to barrel core {:.2} mm",
            1000. * (closest + 0.008)
        );
        assert!(closest >= -0.008);
    }

    #[test]
    fn loaded_digits_curve_over_the_ribs_and_along_the_receiver() {
        for height in [1.75, 1.25, 0.5] {
            for aim in [0., 1.] {
                let mut f = Figure::with_aim(&Rig::new(height, 0., 0.), 0., Vec3::ZERO, 0., aim);
                super::super::AimSpring::default().pose(&mut f, 0.);
                let b = action_grip(&f, 0.);
                for (first, range) in [(FINGER1_1_L, 15. ..=35.), (FINGER2_1_R, 5. ..=15.)] {
                    let [a, b, c] = [first, first + 1, first + 2]
                        .map(|i| b[i].rotation * (BONES[i].tail - BONES[i].head));
                    for bend in [a.angle_between(b), b.angle_between(c)] {
                        let degrees = bend.to_degrees();
                        assert!(
                            range.contains(&degrees),
                            "{height} m aim {aim} finger {first}: {degrees}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn fingertip_pads_contact_the_rifle_and_binocular_capsules() {
        let mut worst = 0f32;
        for glasses in [false, true] {
            for high in [false, true] {
                let mut f =
                    Figure::with_aim(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0., f32::from(high));
                let at = if glasses {
                    f = crate::client::binoculars::local(
                        &crate::sim::Player {
                            slot: crate::sim::WeaponSlot::Binoculars,
                            ..default()
                        },
                        f32::from(high),
                    );
                    f.arms * f.hold.unwrap().pair
                } else {
                    super::super::AimSpring::default().pose(&mut f, 0.);
                    f.arms * ArmJoint::Rifle.pose(&f) * Transform::from_translation(injury::RIFLE)
                };
                let mut d = f.drivers();
                close(&mut d, at, glasses);
                let b = solve_grip(&d);
                for (i, side) in [-1., 1.].into_iter().enumerate() {
                    if glasses && !high && i == 0 {
                        continue;
                    }
                    let local = |p: Vec3| at.rotation.inverse() * (p - at.translation);
                    if glasses && ((high && i == 0) || (!high && i == 1)) {
                        // The middle pad wraps farther than the ring on
                        // both barrels and farther than the raised index.
                        let [_, index, middle, ring, little] =
                            FIRST[i].map(|j| local(tip(&b, j)).y);
                        assert!(ring - middle > 0.003 && little - ring > 0.003);
                        assert!(index - middle > 0.003);
                    }
                    for (j, base) in FIRST[i].into_iter().enumerate() {
                        let shape = if glasses {
                            barrel(side)
                        } else if i == 0 {
                            GUARD
                        } else if j == 0 {
                            THROAT
                        } else {
                            GRIP
                        };
                        let p = local(tip(&b, base));
                        let gap = shape.gap(p);
                        if !glasses && (i, j) == (1, 1) {
                            // The trigger finger rests along the receiver.
                            assert!(p.x > 0.035 && p.y > -0.105);
                            continue;
                        }
                        let min_gap = clearance(&b, base, local, shape);
                        // The padded contact proxy extends 8 mm outside the hard core.
                        assert!(
                            min_gap >= -0.008,
                            "joint inside prop {glasses} {high} {i} {j} {min_gap}"
                        );
                        worst = worst.max(gap.abs());
                        assert!(gap.abs() < 0.003, "gap {gap}");
                        for other in FIRST[i].iter().take(j) {
                            let separation = p.distance(local(tip(&b, *other)));
                            assert!(separation > 0.012, "{glasses} {high} {i} {j} {separation}");
                        }
                    }
                }
            }
        }
        println!("Maximum fingertip gap {:.3} mm", 1000. * worst);
    }

    // Match the tapered armour, raised grip ring and hood in binoculars::parts.
    // The opening extends forward from the recessed glass along -Z. A finger
    // can block it without touching the circular rim.
    fn optics_clearance(p: Vec3, side: f32) -> (f32, f32) {
        let r = p.xy().distance(vec2(side * 34., 0.));
        let z = -p.z;
        let cylinder = |start: f32, end: f32, radius: f32| (r - radius).max(start - z).max(z - end);
        let taper = 22.5 + 5. * ((z - 24.) / 98.).clamp(0., 1.);
        let barrel = cylinder(0., 24., 21.)
            .min(cylinder(24., 122., taper))
            .min(vec2(r - 26., z - 92.).length() - 2.8)
            .min(cylinder(120., 146., 30.5))
            .min(vec2(r - 28.5, z - 146.).length() - 3.);
        (barrel, (r - 23.6).max(130. - z))
    }

    #[test]
    fn moving_gloves_keep_the_pads_out_of_both_objectives() {
        // Bone tails miss the fabric on the inside of a curled knuckle.
        // Skin both gloves with the same weights as the rendered soldier.
        let model = gltf::Gltf::from_slice(include_bytes!("../assets/kit/soldier.glb")).unwrap();
        let glove = model.meshes().find(|m| m.name() == Some("glove")).unwrap();
        let part = glove.primitives().next().unwrap();
        let read = part.reader(|_| model.blob.as_deref());
        let vertices: Vec<_> = read
            .read_positions()
            .unwrap()
            .zip(read.read_joints(0).unwrap().into_u16())
            .zip(read.read_weights(0).unwrap().into_f32())
            .collect();
        assert!(!vertices.is_empty());
        for height in [1.75, 1.25, 0.5] {
            let player = crate::sim::Player {
                height,
                slot: crate::sim::WeaponSlot::Binoculars,
                ..default()
            };
            let mut barrel = f32::INFINITY;
            let mut opening = f32::INFINITY;
            for step in 0..=200 {
                let f = crate::client::binoculars::local(&player, step as f32 / 200.);
                let pair = f.arms * f.hold.unwrap().pair;
                let mut d = f.drivers();
                close(&mut d, pair, true);
                let bones = solve(&d);
                for &((p, joints), weights) in &vertices {
                    let mut v = Vec3::ZERO;
                    for (joint, weight) in joints.into_iter().zip(weights) {
                        let j = usize::from(joint);
                        v += bones[j].transform_point(Vec3::from(p) - BONES[j].head) * weight;
                    }
                    let mm = pair.rotation.inverse() * (v - pair.translation) * 1000.;
                    for side in [-1., 1.] {
                        let (body, lens) = optics_clearance(mm, side);
                        barrel = barrel.min(body);
                        opening = opening.min(lens);
                    }
                }
            }
            println!("height {height}: glove to barrel {barrel:.2} mm, opening {opening:.2} mm");
            assert!(
                opening > 0. && barrel > 0.,
                "height {height}: {opening}, {barrel} mm"
            );
        }
    }

    #[test]
    fn curl_stops_at_the_near_surface_and_leaves_the_free_hand_alone() {
        let ball = Capsule(Vec3::NEG_Y, Vec3::Y, 0.5);
        let curl = ball.curl(|step| Vec3::X * (2. * step as f32 / STEPS as f32 - 1.));
        assert!((curl - 0.25).abs() < 0.001);
        let mut f = Figure::new(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0.);
        injury::hold_glasses(&mut f, false);
        let mut d = f.drivers();
        let open = d.fingers[0];
        let prop = f.arms * f.hold.unwrap().pair;
        close(&mut d, prop, true);
        assert_eq!(d.fingers[0], open);
        let before = d.fingers[1];
        close(&mut d, prop * Transform::from_xyz(0.003, 0., 0.), true);
        assert!(
            before
                .into_iter()
                .zip(d.fingers[1])
                .any(|(a, b)| (a - b).abs() > 0.01)
        );
    }
}
