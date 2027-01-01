//! Close each glove on the prop in its own frame. Bone tails run through
//! the centres of padded fingertips, so the contact capsules include the
//! thickness of the glove.
use super::ArmJoint;
use crate::{injury, skeleton::*};
use bevy::prelude::*;
use std::sync::LazyLock;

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
        if let Some(pair) = children.iter().find_map(|child| match parts.get(child) {
            Ok((ArmJoint::Binoculars, at)) => Some(*at),
            _ => None,
        }) {
            close(d, d.arms * pair, true);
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

fn close(d: &mut Drivers, prop: Transform, glassing: bool) {
    let b = solve(d);
    let inverse = prop.rotation.inverse();
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        let local = |v: Vec3| inverse * (v - prop.translation);
        let held = local(d.held[i]);
        let pair = barrel(side);
        let mut grasp = 1.;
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
        } else if i == 0 && held.distance(injury::CARRY_SUPPORT) > 0.026 {
            // Free hand or in transit to the magazine.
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
                (_, 0, 0) | (_, 1, 1) => continue,
                (_, 0, _) => GUARD,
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
    let mut b = solve(d);
    let Some(rifle) = d.rifle else { return b };
    // Keep the index outside the trigger guard. Share the curve
    // between both hinges instead of lifting a straight finger at the base.
    let index = FIRST[1][1];
    let mut at = b[index].translation;
    for (j, slope) in [vec2(0.17, 0.31), vec2(0.045, 0.13), vec2(-0.05, -0.05)]
        .into_iter()
        .enumerate()
    {
        let bone = index + j;
        let rest = BONES[bone].tail - BONES[bone].head;
        let along = rifle * slope.extend(-1.).normalize();
        let rotation = Quat::from_rotation_arc(d.hands[1] * rest.normalize(), along) * d.hands[1];
        b[bone] = Transform::from_translation(at).with_rotation(rotation);
        at += rotation * rest;
    }
    let axis = rifle.inverse() * (d.held[1] - d.held[0]);
    // A hand in transit to the magazine must be free to turn.
    let reach = ((axis.z - 0.145) / 0.022).clamp(0., 1.);
    let grip = reach * reach * (3. - 2. * reach);
    if grip > 0. {
        let origin = d.held[1] - rifle * (injury::PALM - Vec3::Z * 0.008);
        let tilt = (GUARD.1 - GUARD.0).normalize();
        let up = Vec3::X.cross(tilt);
        let frame = rifle * Quat::from_mat3(&Mat3::from_cols(Vec3::X, up, -tilt));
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
            let mut at = b[first].translation.lerp(point(angle, along), grip);
            for j in 0..3 {
                let bone = first + j;
                let rest = BONES[bone].tail - BONES[bone].head;
                let length = rest.length();
                let forward = if finger == 0 {
                    [0.76, 0.91, 0.985][j]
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::injury::{Figure, Rig};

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
                        let local = |p: Vec3| at.rotation.inverse() * (p - at.translation);
                        let p = local(tip(&b, base));
                        let gap = shape.gap(p);
                        if !glasses && (i, j) == (1, 1) {
                            // The trigger finger lies straight outside the receiver.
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
