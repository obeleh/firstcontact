//! Reduced coordinates for the soldier. The origin of each link is its
//! proximal joint. A child shares that point with its parent exactly, even
//! during impacts. Angles are in radians, dimensions in metres and kg.
use super::limits::*;
use super::{Figure, RIFLE, kit};
use crate::skeleton::{self as sk, Drivers};
use avian3d::dynamics::solver::solver_body::SolverBody;
use bevy::prelude::*;

pub(super) const CHEST: usize = 0;
pub(super) const SEAT: usize = 1;
pub(super) const SKULL: usize = 2;
pub(super) const THIGH: [usize; 2] = [3, 6];
pub(super) const ARM: [usize; 2] = [9, 12];
pub(super) const GUN: usize = 15;
pub(super) const COUNT: usize = GUN + 1;
pub(super) const SIDES: [f32; 2] = [-1., 1.];

pub(super) fn neck() -> Vec3 {
    sk::BONES[sk::NECK01].head - sk::PELVIS
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Joint {
    Free,
    Waist,
    Neck,
    Hip(f32),
    Knee,
    Ankle,
    Shoulder(f32),
    Elbow(f32),
    Wrist(f32),
}

fn wrist_frames(side: f32) -> (Quat, Quat) {
    // X is along the forearm, Z on the thumb side. Deviation tilts
    // the thumb along the forearm without changing pronation.
    let frame = |x: Vec3, z: Vec3| Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z));
    (
        frame(Vec3::X * side, Vec3::NEG_Z),
        frame(sk::forearm(side), thumb_side(side)),
    )
}

impl Joint {
    pub fn bounds(self) -> (Vec3, Vec3) {
        use Joint::*;
        let symmetric = |a: f32| (-a, a);
        let [(a, b), (c, d), (e, f)] = match self {
            Free => [symmetric(f32::INFINITY); 3],
            // Keep the combined bend inside the lumbar cone. The vest
            // and belt share its origin and constrain extension.
            Waist => [
                symmetric(SPINE_TWIST * 0.65),
                symmetric(SPINE_BEND * 0.46),
                symmetric(SPINE_BEND * 0.35),
            ],
            // The helmet rim meets the carrier before the bare neck
            // reaches simultaneous full chin tuck and lateral flexion.
            // Keep extension available for the live prone sight line.
            Neck => [
                symmetric(NECK_YAW),
                (NECK_PITCH.0.max(-0.43), NECK_PITCH.1),
                symmetric(NECK_ROLL.min(0.32)),
            ],
            Hip(_) => [HIP_FLEX, HIP_ABDUCT, symmetric(HIP_TURN)],
            Knee => [(0., KNEE_FLEX), (0., 0.), (0., 0.)],
            Ankle => [symmetric(ANKLE_TURN), ANKLE_PITCH, symmetric(ANKLE_ROLL)],
            Shoulder(_) => [
                (-SHOULDER_BACK.asin(), 2.7),
                (-SHOULDER_ACROSS.asin(), 1.42),
                symmetric(2.6),
            ],
            // The skin's two-bone solver stops 0.1 mm short of lockout.
            Elbow(_) => [(0.04, ELBOW_FLEX), (0., 0.), (0., 0.)],
            Wrist(_) => [
                symmetric(FOREARM_TWIST),
                symmetric(WRIST_DEVIATE),
                WRIST_FLEX,
            ],
        };
        (vec3(a, c, e), vec3(b, d, f))
    }

    pub fn rotation(self, q: Vec3) -> Quat {
        use Joint::*;
        match self {
            Free => Quat::IDENTITY,
            Waist | Neck | Ankle => Quat::from_euler(EulerRot::YXZ, q.x, q.y, q.z),
            Hip(s) | Shoulder(s) => {
                let dir =
                    Quat::from_rotation_x(q.x) * (Quat::from_rotation_z(s * q.y) * Vec3::NEG_Y);
                if matches!(self, Hip(_)) {
                    // Twist is measured from the shortest swing by the
                    // anatomical test, not from the Euler flexion plane.
                    Quat::from_rotation_arc(Vec3::NEG_Y, dir) * Quat::from_rotation_y(s * q.z)
                } else {
                    Quat::from_rotation_arc(Vec3::X * s, dir) * Quat::from_rotation_x(s * q.z)
                }
            }
            Knee => Quat::from_rotation_x(-q.x),
            Elbow(s) => Quat::from_rotation_y(s * q.x),
            Wrist(s) => {
                let (to, from) = wrist_frames(s);
                to * Quat::from_euler(EulerRot::XYZ, q.x, q.y, q.z) * from.inverse()
            }
        }
    }

    pub fn hinge(self) -> bool {
        matches!(self, Self::Elbow(_) | Self::Knee)
    }
}

pub(super) struct Link {
    pub joint: Joint,
    pub parent: usize,
    pub socket: Vec3,
    pub q: Vec3,
    pub target: Vec3,
    pub at: Transform,
    pub mass: f32,
    pub com: Vec3,
    pub inertia: Mat3,
    pub body: SolverBody,
}

impl Link {
    pub(super) fn new(
        joint: Joint,
        parent: usize,
        socket: Vec3,
        q: Vec3,
        mass: f32,
        com: Vec3,
        size: Vec3,
    ) -> Self {
        let (lo, hi) = joint.bounds();
        let q = q.clamp(lo, hi);
        // Principal moments for the link's bounding box.
        let sq = size * size;
        Self {
            joint,
            parent,
            socket,
            q,
            target: q,
            at: Transform::IDENTITY,
            mass,
            com,
            inertia: Mat3::from_diagonal((Vec3::splat(sq.element_sum()) - sq) * (mass / 12.)),
            body: SolverBody::default(),
        }
    }

    pub fn centre(&self) -> Vec3 {
        self.at.transform_point(self.com)
    }

    // A delayed snapshot may place the wound beyond a short forearm.
    // Bound the kick by reducing the impulse, preserving both direction
    // and the true lever about the mass centre, alive or falling.
    pub fn impact_impulse(&self, dir: Vec3, point: Vec3) -> Vec3 {
        let torque = (point - self.centre()).cross(dir);
        let spin = (self.inertia.inverse() * (self.at.rotation.inverse() * torque)).length();
        dir * (self.mass * 3.).min(12.).min(12. / spin.max(1e-6))
    }

    // Avian's Forces::apply_linear_impulse_at_point for a standalone
    // SolverBody. Inertia here is in the link frame.
    pub fn apply_linear_impulse_at_point(&mut self, impulse: Vec3, point: Vec3) {
        let r = self.at.rotation;
        let angular = (point - self.centre()).cross(impulse);
        self.body.linear_velocity += impulse / self.mass;
        self.body.angular_velocity += r * (self.inertia.inverse() * (r.inverse() * angular));
    }

    pub fn place(&mut self, parent: Transform) {
        self.at = Transform::from_translation(parent.transform_point(self.socket))
            .with_rotation((parent.rotation * self.joint.rotation(self.q)).normalize());
    }
}

pub(super) type RigBodies = [Link; COUNT];

fn yxz(q: Quat) -> Vec3 {
    q.to_euler(EulerRot::YXZ).into()
}

pub(super) fn live(f: &Figure) -> Drivers {
    let mut d = f.drivers();
    d.chest = kit::Joint::Chest.pose(f);
    d.feet = SIDES.map(|s| f.boot(s) * Quat::from_rotation_y(s * 0.08));
    d
}

pub(super) fn spawn(f: &Figure) -> RigBodies {
    use Joint::*;
    let d = live(f);
    let t = turns(&d, [0.; 2]);
    let chest = d.chest;
    let pelvis = d.pelvis * chest.rotation;
    let mut bodies = Vec::with_capacity(COUNT);
    let mut trunk = Link::new(
        Free,
        CHEST,
        Vec3::ZERO,
        Vec3::ZERO,
        29.,
        vec3(0., 0.309, 0.),
        vec3(0.39, 0.46, 0.32),
    );
    trunk.at = chest;
    bodies.push(trunk);
    bodies.push(Link::new(
        Waist,
        CHEST,
        Vec3::ZERO,
        yxz(t.pelvis),
        12.,
        vec3(0., 0.025, 0.),
        vec3(0.34, 0.22, 0.24),
    ));
    bodies.push(Link::new(
        Neck,
        CHEST,
        neck(),
        yxz(t.head),
        5.6,
        crate::injury::HEAD_PIVOT - neck(),
        vec3(0.24, 0.29, 0.27),
    ));
    for (i, s) in SIDES.into_iter().enumerate() {
        let j = THIGH[i];
        let (thigh, shin, _) = t.legs[i];
        let bend = shin.angle_between(Vec3::NEG_Y);
        let twist = if bend < 0.03 {
            0.
        } else {
            (s * shin.x).atan2(shin.z)
        };
        let q = vec3(
            (-thigh.z).atan2(-thigh.y),
            (s * thigh.x).clamp(-1., 1.).asin(),
            twist,
        );
        let hip = pelvis.inverse() * (d.hips[i] - chest.translation);
        let a = d.hips[i].distance(d.knees[i]);
        let b = d.knees[i].distance(d.ankles[i]);
        bodies.push(Link::new(
            Hip(s),
            SEAT,
            hip,
            q,
            8.,
            Vec3::NEG_Y * a * 0.44,
            vec3(0.17, a, 0.17),
        ));
        bodies.push(Link::new(
            Knee,
            j,
            Vec3::NEG_Y * a,
            Vec3::X * bend,
            4.,
            Vec3::NEG_Y * b * 0.44,
            vec3(0.14, b, 0.14),
        ));
        // A live bent knee may point farther out than the hip can
        // rotate. Refit its swing to the original ankle after limiting
        // twist. Keep both bone lengths and the knee hinge exact.
        let goal = pelvis.inverse() * (d.ankles[i] - d.hips[i]);
        let leg = &mut bodies[j];
        if (leg.q.z - twist).abs() > 1e-4 {
            let at = |q| {
                Hip(s).rotation(q)
                    * (Vec3::NEG_Y * a + Quat::from_rotation_x(-bend) * Vec3::NEG_Y * b)
            };
            let (lo, hi) = leg.joint.bounds();
            for _ in 0..5 {
                for axis in [Vec3::X, Vec3::Y] {
                    let p = at(leg.q);
                    let slope = (at(leg.q + axis * 0.001) - p) * 1000.;
                    let adjustment = slope.dot(goal - p) / (slope.length_squared() + 0.001);
                    leg.q = (leg.q + axis * adjustment).clamp(lo, hi);
                }
            }
        }
        let lower = pelvis * Hip(s).rotation(bodies[j].q) * Knee.rotation(bodies[j + 1].q);
        bodies.push(Link::new(
            Ankle,
            j + 1,
            Vec3::NEG_Y * b,
            yxz(lower.inverse() * d.feet[i]),
            1.5,
            vec3(0., -0.01, -0.05),
            vec3(0.12, 0.13, 0.28),
        ));
    }
    for (i, s) in SIDES.into_iter().enumerate() {
        let j = ARM[i];
        let arm = t.arms[i];
        let v = arm.upper;
        let q = vec3(
            (-v.z).atan2(-v.y),
            (s * v.x).clamp(-1., 1.).asin(),
            arm.roll,
        );
        let shoulder = chest.rotation.inverse() * (d.shoulders[i] - chest.translation);
        let a = Vec3::X * s * sk::UPPER_ARM;
        let b = Vec3::X * s * sk::FOREARM;
        bodies.push(Link::new(
            Shoulder(s),
            CHEST,
            shoulder,
            q,
            2.4,
            a * 0.48,
            vec3(sk::UPPER_ARM, 0.15, 0.15),
        ));
        bodies.push(Link::new(
            Elbow(s),
            j,
            a,
            Vec3::X * arm.flex,
            1.6,
            b * 0.45,
            vec3(sk::FOREARM, 0.12, 0.12),
        ));
        let (to, from) = wrist_frames(s);
        let wrist = (to.inverse() * arm.hand * from)
            .to_euler(EulerRot::XYZ)
            .into();
        bodies.push(Link::new(
            Wrist(s),
            j + 1,
            b,
            wrist,
            0.65,
            sk::forearm(s) * 0.09,
            vec3(0.15, 0.14, 0.15),
        ));
    }
    // The free link follows the prop actually in hand. A rifle mount
    // under the optics pose is only a hidden render parent.
    let (at, mass, com, size) = if let Some(hold) = f.hold {
        (
            f.arms * hold.pair,
            0.85,
            vec3(0., 0., -0.08),
            vec3(0.13, 0.063, 0.15),
        )
    } else {
        let frame = f.arms * kit::ArmJoint::Rifle.pose(f);
        (
            Transform::from_translation(frame.transform_point(RIFLE)).with_rotation(frame.rotation),
            3.8,
            vec3(0., -0.08, -0.38),
            vec3(0.08, 0.25, 0.94),
        )
    };
    let mut prop = Link::new(Free, GUN, Vec3::ZERO, Vec3::ZERO, mass, com, size);
    prop.at = at;
    bodies.push(prop);
    for j in 1..GUN {
        let parent = bodies[bodies[j].parent].at;
        bodies[j].place(parent);
    }
    bodies.try_into().ok().unwrap()
}

pub(super) const SLACK: [f32; 5] = [0.35, 0.18, 0.22, 0.25, 0.28];

pub(super) fn drivers(b: &RigBodies) -> Drivers {
    let mut d = sk::rest_drivers();
    d.chest = b[CHEST].at;
    d.arms = d.chest;
    d.pelvis = b[SEAT].at.rotation * d.chest.rotation.inverse();
    d.head = b[SKULL].at * Transform::from_translation(-neck());
    d.rifle = None;
    for (i, s) in SIDES.into_iter().enumerate() {
        let j = THIGH[i];
        d.hips[i] = b[j].at.translation;
        d.knees[i] = b[j + 1].at.translation;
        d.ankles[i] = b[j + 2].at.translation;
        d.feet[i] = b[j + 2].at.rotation;
        let j = ARM[i];
        d.shoulders[i] = b[j].at.translation;
        d.elbows[i] = b[j + 1].at.translation;
        d.hands[i] = b[j + 2].at.rotation;
        d.held[i] = b[j + 2].at.translation - sk::wrist(s, Vec3::ZERO, d.hands[i]);
        d.fingers[i] = SLACK;
    }
    d
}
