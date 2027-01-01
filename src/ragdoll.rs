//! Draw-only rigid bodies. Each death owns a small, isolated solver island
//! so neither its contacts nor its clock can affect shot resolution.
use super::{limits, parade_fall};
use crate::client::kit;
use crate::{
    injury::{self, Figure, Health, Limb, RIFLE, Region, Rig},
    sim::{Range, STAND_HEIGHT},
    skeleton::{self, Drivers},
};
use bevy::prelude::*;

#[path = "ragdoll_contact.rs"]
mod collision;
#[path = "ragdoll_rig.rs"]
mod rig;
#[path = "ragdoll_solver.rs"]
mod solver;
#[path = "trace_ragdoll.rs"]
mod trace;
use collision::{Contact, Shape, contacts};
use rig::*;

const H: f32 = 1. / 120.;
const POWERED: f32 = 0.36;
const SLEEP: f32 = 0.14;

// Keep the two most recent rendered poses, including the stride, lean,
// weapon lag and flinch. Root travel comes from the incoming velocity:
// remote interpolation and the in-place parade need not move the root.
#[derive(Default)]
pub(in crate::client::kit) struct History {
    last: Option<(Figure, f32)>,
    previous: Option<(Figure, f32, f32)>,
}
impl History {
    pub(in crate::client::kit) fn sample(&mut self, f: &Figure, yaw: f32, dt: f32) {
        self.previous = self
            .last
            .replace((*f, yaw))
            .map(|(f, old)| (f, old - yaw, dt));
    }
}

struct Island {
    links: RigBodies,
    shapes: Vec<Shape>,
    quiet: f32,
    plants: collision::Plants,
    initialized: bool,
    released: u32,
}

pub struct Collapse {
    pub region: Option<Region>,
    speed: Vec3,
    direction: Vec3,
    seed: u64,
    height: f32,
    stride: f32,
    elapsed: f32,
    view_time: f32,
    remainder: f32,
    island: Option<Box<Island>>,
    shift: Vec3,
}

pub fn collapsed_rig(_: Health, c: &Collapse) -> Rig {
    Rig::new(c.height, 0., 0.)
}

impl Collapse {
    pub fn new(region: Option<Region>, speed: Vec3, yaw: f32) -> Self {
        Self::with_impact(region, None, speed, yaw, 0)
    }

    pub fn with_impact(
        region: Option<Region>,
        dir: Option<Vec3>,
        speed: Vec3,
        yaw: f32,
        seed: u64,
    ) -> Self {
        let parade = if dir.is_none() {
            parade_fall(yaw)
        } else {
            None
        };
        let inv = Quat::from_rotation_y(-yaw);
        let direction = dir
            .or(parade.map(|p| p.1))
            .map_or(Vec3::NEG_Z, |d| inv * d)
            .normalize_or(Vec3::NEG_Z);
        Self {
            region: region.or(parade.map(|p| p.0)),
            speed: inv * speed,
            direction,
            seed,
            height: STAND_HEIGHT,
            stride: 0.,
            elapsed: 0.,
            view_time: 0.,
            remainder: 0.,
            island: None,
            shift: Vec3::ZERO,
        }
    }

    pub fn with_stance(mut self, h: f32) -> Self {
        self.height = h;
        self
    }
    pub(crate) fn with_stride(mut self, s: f32) -> Self {
        self.stride = s;
        self
    }

    pub(in crate::client::kit) fn from_live(mut self, history: &mut History) -> Self {
        if let Some((f, _)) = history.last.take() {
            self.start(&f, history.previous.take());
        }
        self
    }

    fn start(&mut self, f: &Figure, previous: Option<(Figure, f32, f32)>) {
        let mut b = spawn(f);
        if let Some((old, turn, dt)) = previous.filter(|p| (0.001..=0.15).contains(&p.2)) {
            let rotate = Quat::from_rotation_y(turn);
            for (link, prev) in b.iter_mut().zip(spawn(&old)) {
                link.body.linear_velocity =
                    ((link.centre() - rotate * prev.centre()) / dt).clamp_length_max(8.);
                link.body.angular_velocity =
                    ((link.at.rotation * (rotate * prev.at.rotation).inverse()).to_scaled_axis()
                        / dt)
                        .clamp_length_max(12.);
            }
        }
        for link in &mut b {
            link.body.linear_velocity += self.speed;
        }
        let dir = self.direction;
        let side = if dir.x.abs() > 0.2 {
            dir.x.signum()
        } else if self.seed % 2 == 0 {
            1.
        } else {
            -1.
        };
        let i = usize::from(side < 0.);
        let struck = match self.region {
            Some(Region::Head) => SKULL,
            Some(Region::Pelvis | Region::Abdomen) => SEAT,
            Some(Region::Thigh) => THIGH[i],
            Some(Region::Shin) => THIGH[i] + 1,
            Some(Region::UpperArm) => ARM[i],
            Some(Region::Forearm) => ARM[i] + 1,
            _ => CHEST,
        };
        let variant = ((self.seed % 5) as f32 - 2.) * 0.06;
        // Transfer momentum to the loaded trunk as well as the struck
        // link. No linear or angular attachment to the rifle survives.
        let forward = (-dir.z).max(0.);
        let low = ((0.8 - f.chest.translation.y) / 0.28).clamp(0., 1.);
        // In the staggered ready stance the leading knee has room
        // to extend. Folding it under the carrier can leave the pelvis
        // balanced above the helmet. Let the trailing knee yield first.
        let stagger = (f.shins[1].end().z - f.shins[0].end().z) / 0.17;
        let load = forward.powi(4) * stagger.abs().min(1.) * (1. - low);
        let brace = side.lerp(stagger.signum(), load);
        let push = (dir + Vec3::X * brace * (0.075 + 0.145 * forward)).normalize_or(dir)
            * (1. - 0.8 * f.prone);
        b[struck].body.linear_velocity += dir * (12. / b[struck].mass).min(3.);
        let broadside = dir.x.powi(4);
        // The pack carries the shoulders forward. A direct hip hit
        // already supplies the pelvis with its share of the impulse.
        let drive = 1.9 + variant * dir.z.max(0.) - 0.25 * broadside + 0.55 * forward;
        b[CHEST].body.linear_velocity += push * drive;
        let follow = if struck == SEAT {
            0.2 * forward - 0.35 * broadside
        } else {
            1.2 * forward
        };
        b[SEAT].body.linear_velocity += push * follow;
        b[CHEST].body.angular_velocity += Vec3::Y.cross(push) * 1.5;

        b[GUN].body.linear_velocity += vec3(1.42 + 0.83 * forward, -0.38, -1.18);
        // Roll clear of the supporting wrist as the muzzle dips. A
        // pure forward tumble can wedge the stock against the helmet.
        // From a low hold there is less time to turn before contact.
        let release = dir.x.max(low);
        b[GUN].body.angular_velocity += vec3(-2.6 + 1.25 * release, 2.4 - 3.6 * release, -4.);

        // Drive only relative angles. Nothing prescribes the trajectory
        // or the support points. Catch forward, guard going backwards,
        // reach with the lower arm on a lateral fall.
        b[SKULL].target = vec3(side * 0.46, -0.06, 0.);
        b[SEAT].target = vec3(variant, 0.11, 0.);
        for (i, s) in SIDES.into_iter().enumerate() {
            let reach = (-dir.z).max(dir.x * s).clamp(0., 1.);
            let j = ARM[i];
            b[j].target = vec3(0.18 + 0.98 * reach, 0.49 + variant * s, -0.18);
            // On a broadside hit reach ahead of the ribs before the
            // trunk rolls over it. The firing and support hands start
            // on different sides of the stock. Keep the elbow moving
            // out as the palm loads, without pinning either to a path.
            let catch = (s * dir.x).max(0.).powi(4);
            b[j].target = b[j].target.lerp(vec3(0.85, 0., -0.36), catch);
            b[j + 1].target.x = 0.59 - 0.29 * reach + 0.55 * forward;
            b[j + 2].target = Vec3::ZERO;
            let j = THIGH[i];
            // Leave room between the knees as the elbows yield.
            // A deep bilateral squat catches the hips above the heels
            // and keeps the trunk braced on both hands.
            let lateral = dir.x.abs();
            b[j].target = vec3(
                0.34 + dir.z.max(0.) * 0.34 - forward * 0.20 + s * dir.x * 0.18,
                0.28 + 0.22 * forward + s * variant * (1. - 0.42 * forward),
                -0.34,
            );
            b[j + 1].target.x =
                0.78 - 0.18 * forward + 0.24 * lateral + (0.22 - 0.02 * forward) * s * brace;
            // Keep the loaded knee under the firing shoulder on a
            // rightward fall, as the stock clears that side.
            b[j + 1].target.x += (0.08 + 0.18 * s) * catch;
            b[j + 2].target = vec3(-s * 0.05, -0.24 - 0.34 * forward, 0.);
            for leg in &mut b[j..j + 3] {
                leg.target = leg.target.lerp(leg.q, low);
            }
        }
        for link in &mut b {
            if matches!(link.joint, Joint::Shoulder(_)) {
                link.target = link.target.lerp(vec3(2., 0.9, link.q.z), f.prone);
            } else if matches!(link.joint, Joint::Elbow(_)) {
                link.target.x = link.target.x.lerp(0.33, f.prone);
            } else if link.joint != Joint::Neck {
                link.target = link.target.lerp(link.q, f.prone);
            }
        }
        self.island = Some(Box::new(Island {
            shapes: collision::shapes(&b),
            links: b,
            quiet: 0.,
            plants: Default::default(),
            initialized: false,
            released: 0,
        }));
    }

    pub(crate) fn advance(&mut self, map: &Range, base: Transform, dt: f32) -> Transform {
        if self.island.is_none() {
            let speed = self.speed.with_y(0.);
            let rig = collapsed_rig(Health::default(), self);
            let f = |stride| Figure::new(&rig, stride, speed, 0.);
            let step = speed.length() * injury::gait_rate(speed, self.height) * H;
            self.start(&f(self.stride), Some((f(self.stride - step), 0., H)));
        }
        let island = self.island.as_mut().unwrap();
        if !island.initialized {
            island.initialized = true;
            // The live rig can roll a heel past its ankle stop. Resolve
            // initial overlaps without adding separation energy.
            let b = &mut island.links;
            trace::projection(b, base, false);
            for _ in 0..6 {
                let c = contacts(b, &island.shapes, map, base, 0);
                if !c.iter().any(|c| c.gap < -0.003) {
                    break;
                }
                solver::step(b, &c, None);
            }
            trace::projection(b, base, true);
        }
        let dt = dt.clamp(0., 0.25);
        // DeathView and sight easing keep their own clock. A short prone
        // fall can go to sleep before the camera has reached the head.
        self.view_time += dt;
        self.remainder += dt;
        while self.remainder >= H - 1e-7 {
            self.remainder -= H;
            if island.quiet >= SLEEP {
                self.remainder = 0.;
                break;
            }
            let b = &mut island.links;
            collision::release(b, &island.shapes, &mut island.released);
            let mut c = contacts(b, &island.shapes, map, base, island.released);
            island.plants.update(&mut c, b);
            let speed = b[..GUN]
                .iter()
                .map(|l| l.body.linear_velocity.length())
                .fold(0., f32::max);
            let fade = ((POWERED - self.elapsed) / 0.15).clamp(0., 1.);
            solver::step(b, &c, Some((speed * 0.1).min(0.8) * fade));
            self.elapsed += H;
            // Dissipate rolling and rocking once the trunk is supported.
            // After a prolonged landing, damp the smaller rebounds too.
            // Free flight and the independent rifle retain gravity.
            let supported = |i| {
                c.iter()
                    .any(|p| p.a == i && p.b == COUNT && p.normal.y > 0.4 && p.gap < 0.005)
            };
            let landed = supported(CHEST) || supported(SKULL);
            let settling = self.elapsed > 2.25 && (landed || supported(SEAT));
            if landed || settling {
                for l in &mut b[..GUN] {
                    let drag = if settling && speed < 0.85 {
                        0.46
                    } else if settling {
                        0.91
                    } else if l.body.linear_velocity.length_squared() < 0.065 {
                        0.81
                    } else {
                        0.985
                    };
                    l.body.angular_velocity *= drag;
                    l.body.linear_velocity *= drag;
                }
            }
            let resting = b.iter().all(|l| {
                l.body.linear_velocity.length() < 0.15 && l.body.angular_velocity.length() < 1.15
            });
            if resting
                && self.elapsed > POWERED
                && (0..GUN).any(supported)
                && (supported(GUN) || c.iter().any(|p| p.a == GUN && p.gap < 0.005))
            {
                island.quiet += H;
                if island.quiet >= SLEEP {
                    for l in b {
                        l.body.linear_velocity = Vec3::ZERO;
                        l.body.angular_velocity = Vec3::ZERO;
                    }
                }
            } else {
                island.quiet = 0.;
            }
        }
        let pelvis = island.links[SEAT].at.translation;
        self.shift = pelvis.with_y((pelvis.y - 0.09).min(0.));
        Transform::from_translation(base.transform_point(self.shift)).with_rotation(base.rotation)
    }

    pub fn progress(&self) -> f32 {
        super::ease(self.view_time / 0.8)
    }

    fn pose(&self) -> Drivers {
        let mut d = drivers(&self.island.as_ref().unwrap().links, self.elapsed);
        d.chest.translation -= self.shift;
        d.head.translation -= self.shift;
        d.arms.translation -= self.shift;
        for pair in [
            &mut d.hips,
            &mut d.knees,
            &mut d.ankles,
            &mut d.shoulders,
            &mut d.elbows,
            &mut d.held,
        ] {
            for p in pair {
                *p -= self.shift;
            }
        }
        d
    }

    pub(crate) fn figure(&self, rig: &Rig) -> Figure {
        let mut f = Figure::new(rig, self.stride, self.speed.with_y(0.), 0.);
        let d = self.pose();
        f.chest = d.chest;
        f.arms = d.arms;
        f.pelvis = d.pelvis;
        let gun = self.island.as_ref().unwrap().links[GUN].at;
        let local = |p| d.arms.rotation.inverse() * (p - d.arms.translation);
        f.raise = local(gun.translation - self.shift) - RIFLE;
        for (i, s) in SIDES.into_iter().enumerate() {
            f.thighs[i] = Limb::between(d.hips[i], d.knees[i]);
            f.shins[i] = Limb::between(d.knees[i], d.ankles[i]);
            f.shoulders[i] = local(d.shoulders[i]);
            f.elbows[i] = local(d.elbows[i]);
            f.hands[i] = local(d.held[i]);
            f.rolls[i] =
                d.arms.rotation.inverse() * d.hands[i] * skeleton::grip_rotation(s).inverse();
        }
        f
    }

    pub(in crate::client::kit) fn weapon_rotation(&self, f: &Figure) -> Quat {
        f.arms.rotation.inverse() * self.island.as_ref().unwrap().links[GUN].at.rotation
    }

    pub(in crate::client) fn release_hands(&self, d: &mut Drivers) {
        // Discard any live grip IK and finger fitting in skin::drivers.
        *d = self.pose();
    }
}

pub(in crate::client::kit) fn dressed(
    c: &Collapse,
    f: &Figure,
) -> impl Fn(&kit::Joint) -> Transform {
    let d = c.pose();
    move |joint| match *joint {
        kit::Joint::Head => d.head,
        kit::Joint::Chest => d.chest,
        kit::Joint::Boot(s) => {
            let i = usize::from(s > 0.);
            Transform::from_translation(d.ankles[i])
                .with_rotation(d.feet[i] * Quat::from_rotation_y(-s * 0.08))
        }
        _ => joint.pose(f),
    }
}
#[cfg(test)]
#[path = "ragdoll_tests.rs"]
mod tests;
