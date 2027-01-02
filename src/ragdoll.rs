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

#[path = "ragdoll_arm.rs"]
mod arm;
#[path = "ragdoll_contact.rs"]
mod collision;
#[path = "ragdoll_fingers.rs"]
pub(in crate::client::kit) mod fingers;
#[path = "ragdoll_props.rs"]
mod props;
pub(in crate::client::kit) use props::launchers;
#[path = "ragdoll_reaction.rs"]
mod reaction;
#[path = "ragdoll_rig.rs"]
mod rig;
#[path = "ragdoll_solver.rs"]
mod solver;
#[path = "trace_ragdoll.rs"]
mod trace;
use collision::{Contact, Shape, contacts};
pub(in crate::client::kit) use collision::{arm_capsules, chest_capsules};
use rig::*;

const H: f32 = 1. / 120.;
const POWERED: f32 = 0.36;
const SLEEP: f32 = 0.14;

// A grounded kneepad carries the thigh, but it does not support a raised
// boot. Count a second contact only beyond the pad, including another
// limb or a stair under the calf.
fn free_shin(b: &RigBodies, contacts: &[Contact], shin: usize) -> bool {
    let knee = b[shin].at.translation;
    let leg = b[shin + 1].at.translation - knee;
    leg.y > 0.10
        && b[shin].q.x > 0.68
        && !contacts.iter().any(|c| {
            c.gap < 0.005
                && (c.a == shin + 1
                    || c.b == shin + 1
                    || ((c.a == shin || c.b == shin)
                        && (c.point - knee).dot(leg) > 0.25 * leg.length_squared()))
        })
}

// Keep the two most recent rendered poses, including the stride, lean,
// weapon lag and flinch. Root travel comes from the incoming velocity:
// remote interpolation and the in-place parade need not move the root.
#[derive(Default)]
pub(in crate::client::kit) struct History {
    support: arm::Support,
    launcher: Option<props::LauncherHistory>,
    reaction: Option<Box<reaction::Reaction>>,
    last: Option<(Figure, f32)>,
    previous: Option<(Figure, f32, f32)>,
}
impl History {
    // At a fatal cut, the new snapshot may already have advanced
    // the root since the last live sample. The island integrates that
    // same velocity on its first tick. Remove only the shared travel,
    // keeping a stationary replay or a corrected snapshot in place.
    pub(in crate::client::kit) fn interruption_origin(
        &self,
        last: Vec3,
        feet: Vec3,
        speed: Vec3,
        dt: f32,
    ) -> Vec3 {
        if self.last.is_none() || !(0. ..=0.15).contains(&dt) {
            return feet;
        }
        let travel = speed.with_y(0.) * dt;
        let delta = feet - last;
        if delta.length() > travel.length() + 0.05 {
            return feet;
        }
        let axis = travel.normalize_or_zero();
        feet - axis * delta.dot(axis).clamp(0., travel.length())
    }

    pub(in crate::client::kit) fn sample(&mut self, f: &Figure, yaw: f32, dt: f32) {
        self.previous = self
            .last
            .replace((*f, yaw))
            .map(|(f, old)| (f, old - yaw, dt));
    }
}

// The sling runs from the carrier to the receiver. Its endpoints are
// approximated by the mass centres. It can pull, never push.
pub(in crate::client::kit) const SLING: f32 = 0.67;

struct Grip {
    socket: Vec3,
    fingers: [f32; 5],
    rest: [f32; 5],
    duration: f32,
    broken: bool,
    barrel: bool,
}

impl Grip {
    fn new(b: &RigBodies, f: &Figure, seed: u64, i: usize) -> Self {
        let gun = b[GUN].at;
        let hand = b[ARM[i] + 2].centre();
        let phase = (((seed % 101) * 37 + i as u64 * 29) % 101) as f32 / 100.;
        Self {
            socket: gun.rotation.inverse() * (hand - gun.translation),
            fingers: f.drivers().fingers[i],
            rest: SLACK,
            duration: 0.37 + 0.19 * phase,
            barrel: f.hold.is_some(),
            // The carrying hand stays on the right barrel throughout
            // the lift. The other glove only joins it near the eyes.
            broken: f.climbing
                || f.hold.is_some_and(|h| {
                    let palm = h.pair.rotation.inverse() * (f.hands[i] - h.pair.translation);
                    let barrel = vec3(SIDES[i] * 0.034, 0., palm.z.clamp(-0.125, -0.025));
                    palm.distance(barrel) > 0.072
                }),
        }
    }

    fn curl(&self, t: f32) -> [f32; 5] {
        std::array::from_fn(|i| self.fingers[i].lerp(self.rest[i], super::ease(t / self.duration)))
    }

    fn pull(&mut self, b: &mut RigBodies, i: usize, contacts: &[Contact], t: f32) {
        if self.broken || t >= self.duration {
            return;
        }
        let j = ARM[i] + 2;
        let gun = &b[GUN];
        let socket = gun.at.transform_point(self.socket);
        let lever = socket - gun.centre();
        let error = b[j].centre() - socket;
        let slip = b[j].body.linear_velocity - gun.body.velocity_at_point(lever);
        let load = error * 1650. + slip * 44.;
        if contacts
            .iter()
            .any(|c| c.a == j && c.b == COUNT && c.gap <= 0.001)
            || error.length() > if self.barrel { 0.080 } else { 0.18 }
            || load.length() > 330.
        {
            self.broken = true;
            return;
        }
        // Equal and opposite, limited to a weakening grasp. The two
        // sockets can slip independently as the forearms part.
        let limit = if i == 0 { 90. } else { 120. };
        let impulse = load.clamp_length_max(limit) * (H * (1. - super::ease(t / self.duration)));
        b[j].body.linear_velocity -= impulse / b[j].mass;
        if self.barrel {
            // The glove wraps both sides of the short barrel. Transfer
            // translation through the centre and roll with the wrist.
            // A point pull at the back of the hand would spin the light
            // pair about its narrow axis as soon as the elbows part.
            let turn = b[j].body.angular_velocity;
            let pair = &mut b[GUN];
            pair.body.linear_velocity += impulse / pair.mass;
            pair.body.angular_velocity = pair
                .body
                .angular_velocity
                .lerp(turn, 0.22 * (1. - super::ease(t / self.duration)));
        } else {
            b[GUN].apply_linear_impulse_at_point(impulse, socket);
        }
    }
}

struct Island {
    recovery: Option<solver::Recovery>,
    props: props::Props,
    fingers: Option<Vec<fingers::Finger>>,
    optics: bool,
    loose_hands: bool,
    unhooking_gloves: bool,
    grips: [Grip; 2],
    links: RigBodies,
    shapes: Vec<Shape>,
    quiet: f32,
    sleep: Option<collision::Sleep>,
    plants: collision::Plants,
    cache: solver::Cache,
    initialized: bool,
    released: u32,
}

impl Island {
    // The support hand has left the guard. Brake the loose wrist and
    // let the glove open, preserving the padding on ordinary rifle falls.
    fn release_support(&mut self) {
        self.loose_hands = true;
        self.grips[0].fingers = injury::glasses_fingers(false)[0];
        self.grips[0].rest = [0.20, 0.055, 0.08, 0.105, 0.135];
    }
}

enum Impact {
    Point(Vec3),
    Parade(usize),
}

pub struct Collapse {
    impact: Option<Impact>,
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
    #[cfg(test)]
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
            impact: parade.and_then(|p| p.2).map(Impact::Parade),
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

    pub(super) fn at_point(mut self, world: Vec3, feet: Vec3, yaw: f32) -> Self {
        let local = Quat::from_rotation_y(-yaw) * (world - feet);
        self.impact = local.is_finite().then_some(Impact::Point(local));
        self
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
        history.support = default();
        let recovering = history.reaction.take().is_some();
        if let Some((f, _)) = history.last.take() {
            self.start(&f, history.previous.take());
            if recovering {
                let d = f.drivers();
                self.island.as_mut().unwrap().recovery = Some(solver::Recovery {
                    ankles: d.ankles,
                    palms: d.held,
                    elbows: None,
                });
            }
        }
        self
    }

    pub(in crate::client::kit) fn interrupt(
        self,
        history: &mut History,
        action: kit::Handling,
        held: Option<(crate::client::frag::Held, Transform)>,
    ) -> Self {
        let last = history.last;
        let previous = history.previous;
        let mut c = self.from_live(history);
        if let Some((f, _)) = last
            && let Some(island) = c.island.as_mut()
        {
            // While changing an item the animated hand can be quite
            // far from the neutral weapon socket. Use its last contact
            // as a positional goal, just as on an interrupted flinch.
            if history.launcher.is_some() || !action.at_rifle() || held.is_some() {
                let d = f.drivers();
                island.recovery = Some(solver::Recovery {
                    ankles: d.ankles,
                    palms: d.held,
                    elbows: Some([0, 1].map(|i| limits::elbow_of(&d, i).0)),
                });
            }
            // During an exchange the rifle pose is stowed (reload = 1),
            // but Handling still owns the paused magazine stroke.
            if action.draw > 0. && action.reload > 0. {
                island.release_support();
            }
            island.unhooking_gloves = action.item == kit::Item::Grenade && action.draw > 0.;
            // Once the hands come apart, neither wrist is braced by
            // the rifle. Keep braking through the subsequent landing.
            island.loose_hands |= island.unhooking_gloves;
            if let Some(tube) = history.launcher.take() {
                island.props = tube.release(island, c.speed, previous);
            } else {
                island.props = props::Props::take(island, &f, action, held, c.speed, previous);
            }
        }
        c
    }

    fn strike(&self, b: &RigBodies, shapes: &[Shape]) -> (usize, f32, Option<Vec3>) {
        let dir = self.direction;
        let link = |i: usize| match self.region {
            Some(Region::Head) => SKULL,
            Some(Region::Pelvis) => SEAT,
            Some(Region::Abdomen) if self.impact.is_none() => SEAT,
            Some(Region::Thigh) => THIGH[i],
            Some(Region::Shin) => THIGH[i] + 1,
            Some(Region::UpperArm) => ARM[i],
            Some(Region::Forearm) => ARM[i] + 1,
            _ => CHEST,
        };
        let point = match self.impact {
            Some(Impact::Point(p)) => Some(p),
            Some(Impact::Parade(i)) => {
                let s = shapes.iter().find(|s| s.link == link(i)).unwrap();
                let t = match self.region {
                    Some(Region::UpperArm) => 0.1,
                    Some(Region::Head) => 0.9,
                    _ => 0.35,
                };
                Some(b[s.link].at.transform_point(s.ends[0].lerp(s.ends[1], t)) - dir * s.radius)
            }
            None => None,
        };
        let (struck, side) = if let Some(p) = point {
            // Compare the actual posed segments: the hands can cross the
            // midline and a stride can put one leg behind the other.
            let mut struck = link(0);
            let mut side = (p.x - b[struck].centre().x).signum();
            if link(0) != link(1) {
                let mut best = f32::INFINITY;
                for (i, sign) in SIDES.into_iter().enumerate() {
                    let j = link(i);
                    // The shot query includes the boot with the shin
                    // and extends the forearm to the grip.
                    let end = j + usize::from(matches!(
                        self.region,
                        Some(Region::Shin | Region::Forearm)
                    ));
                    for s in shapes.iter().filter(|s| (j..=end).contains(&s.link)) {
                        let [a, z] = s.ends.map(|v| b[s.link].at.transform_point(v));
                        let d = z - a;
                        let t = ((p - a).dot(d) / d.length_squared().max(1e-8)).clamp(0., 1.);
                        let distance = p.distance(a + d * t) - s.radius;
                        if distance < best {
                            best = distance;
                            struck = s.link;
                            side = sign;
                        }
                    }
                }
            }
            // Brace in the direction of a broadside hit regardless
            // of which limb the round entered.
            (
                struck,
                if dir.x.abs() > 0.2 {
                    dir.x.signum()
                } else {
                    side
                },
            )
        } else {
            let side = if dir.x.abs() > 0.2 {
                dir.x.signum()
            } else if self.seed % 2 == 0 {
                1.
            } else {
                -1.
            };
            (link(usize::from(side < 0.)), side)
        };
        (struck, side, point)
    }

    fn start(&mut self, f: &Figure, previous: Option<(Figure, f32, f32)>) {
        let mut b = spawn(f);
        if let Some((old, turn, dt)) = previous.filter(|p| (0.001..=0.15).contains(&p.2)) {
            let rotate = Quat::from_rotation_y(turn);
            // Never estimate velocity across two different props.
            let common = if f.hold.is_some() == old.hold.is_some() {
                COUNT
            } else {
                GUN
            };
            for (link, prev) in b.iter_mut().zip(spawn(&old)).take(common) {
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
        let optics = f.hold.is_some();
        let shapes = collision::shapes(&b, optics);
        let (struck, side, point) = self.strike(&b, &shapes);
        let variant = ((self.seed % 5) as f32 - 2.) * 0.06;
        // Transfer momentum to the loaded trunk as well as the struck
        // link. The weapon retains only the momentum sampled above.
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
        if let Some(p) = point {
            // A delayed snapshot may place the wound beyond a short
            // forearm. Bound the kick by reducing the impulse, preserving
            // its direction and its true lever about the mass centre.
            let l = &mut b[struck];
            let torque = (p - l.centre()).cross(dir);
            let spin = (l.inertia.inverse() * (l.at.rotation.inverse() * torque)).length();
            let impulse = (l.mass * 3.).min(12.).min(12. / spin.max(1e-6));
            l.apply_linear_impulse_at_point(dir * impulse, p);
        } else {
            b[struck].body.linear_velocity += dir * (12. / b[struck].mass).min(3.);
        }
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

        // A nearly straight support arm needs room to fold outside
        // the carrier on a forward catch. Already bent elbows yield
        // under the shoulders instead.
        let extension = ((1. - b[ARM[0] + 1].q.x) / 0.2).clamp(0., 1.);
        let folded = forward * (1. - extension);
        // When the support elbow is tucked across the vest it cannot
        // catch outside the leading leg. Yield onto the trailing knee.
        let tucked = ((-b[ARM[0]].q.y - 0.28) / 0.14).clamp(0., 1.);
        // Drive only relative angles. Nothing prescribes the trajectory
        // or the support points. Catch forward, guard going backwards,
        // reach with the lower arm on a lateral fall.
        b[SKULL].target = vec3(side * 0.46, -0.06, 0.);
        b[SEAT].target = vec3(variant, 0.11, 0.);
        for (i, s) in SIDES.into_iter().enumerate() {
            let reach = (-dir.z).max(dir.x * s).clamp(0., 1.);
            let j = ARM[i];
            b[j].target = vec3(
                0.18 + 0.98 * reach,
                0.49 + 0.46 * extension * load + variant * s,
                -0.18,
            );
            // Let the elbows part on the forward catch. Keep the lower
            // arm low on a broadside hit. The hands start
            // on different sides of the stock. Keep the elbow moving
            // out as the palm loads, without pinning either to a path.
            let catch = (s * dir.x).max(0.).powi(4);
            b[j].target = b[j].target.lerp(vec3(0.12, 0., -0.36), catch);
            b[j + 1].target.x = 0.59 - 0.29 * reach + 0.55 * forward - 0.20 * folded;
            b[j + 2].target = Vec3::ZERO;
            let j = THIGH[i];
            // Leave room between the knees as the elbows yield.
            // A deep bilateral squat catches the hips above the heels
            // and keeps the trunk braced on both hands.
            let lateral = dir.x.abs();
            b[j].target = vec3(
                0.34 + dir.z.max(0.) * 0.34 - forward * 0.20 + s * dir.x * 0.18,
                0.28 + 0.24 * forward + s * variant * (1. - 0.65 * forward),
                -0.34,
            );
            b[j + 1].target.x = 0.78 - 0.14 * forward
                + 0.24 * lateral
                + (0.22 - 0.02 * forward + 0.56 * load * tucked) * s * brace;
            // As the trailing knee folds, let the leading leg extend
            // without driving it past the stop.
            b[j + 1].target.x = b[j + 1].target.x.max(0.04);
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
                link.target = link.target.lerp(vec3(2.35, 0.42, link.q.z), f.prone);
            } else if matches!(link.joint, Joint::Elbow(_)) {
                link.target.x = link.target.x.lerp(0.33, f.prone);
            } else if link.joint != Joint::Neck {
                link.target = link.target.lerp(link.q, f.prone);
            }
        }
        let mut island = Box::new(Island {
            recovery: None,
            props: default(),
            fingers: None,
            optics,
            unhooking_gloves: false,
            loose_hands: false,
            grips: std::array::from_fn(|i| Grip::new(&b, f, self.seed, i)),
            shapes,
            links: b,
            quiet: 0.,
            sleep: None,
            plants: Default::default(),
            cache: Default::default(),
            initialized: false,
            released: 0,
        });
        if injury::reload_phases(f.reload).0 > 0. {
            island.release_support();
        }
        self.island = Some(island);
    }

    pub(crate) fn advance(&mut self, map: &Range, base: Transform, dt: f32) -> Transform {
        let handoff = self.island.is_some();
        if !handoff {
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
            let recovery = island.recovery.take();
            let (fit, horizon) = if handoff {
                (
                    solver::Step::Handoff {
                        recovery: recovery.as_ref(),
                    },
                    0.,
                )
            } else {
                (solver::Step::Spawn, H)
            };
            const PASSES: usize = 6;
            for pass in 0..PASSES {
                let mut c = contacts(b, &island.shapes, map, base, 0, horizon);
                island.unhooking_gloves = island.unhooking_gloves && collision::unhook(&mut c);
                // All fit passes share one skin depth. Keep the hooked
                // palms and sleeves in contact, then ease them apart at
                // full rate on the timed steps.
                if island.unhooking_gloves {
                    for p in &mut c {
                        if (p.a == ARM[1] + 2 && p.b == ARM[0] + 2)
                            || (p.b == CHEST && (ARM[0]..GUN).contains(&p.a))
                        {
                            p.gap = p.gap.max(-collision::SKIN / PASSES as f32);
                        }
                    }
                }
                if (pass >= 3 || recovery.is_none()) && !c.iter().any(|c| c.gap < -0.003) {
                    break;
                }
                solver::step(b, &c, fit, &mut island.cache);
            }
            trace::projection(b, base, true);
        }
        let dt = dt.clamp(0., 0.25);
        // DeathView and sight easing keep their own clock. A short prone
        // fall can go to sleep before the camera has reached the head.
        island.props.step(map, base, dt);
        self.view_time += dt;
        self.remainder += dt;
        // A support can disappear between two fixed ticks. Wake
        // immediately, but do not integrate a partial physics step.
        if island
            .sleep
            .as_mut()
            .is_some_and(|s| !s.unchanged(map, base))
        {
            island.sleep = None;
            island.quiet = 0.;
            island.plants = Default::default();
            island.cache = solver::Cache::after_wake();
        }
        while self.remainder >= H - 1e-7 {
            if island.sleep.is_some() {
                self.remainder = 0.;
                break;
            }
            self.remainder -= H;
            let b = &mut island.links;
            collision::release(b, &island.shapes, &mut island.released);
            let mut c = contacts(b, &island.shapes, map, base, island.released, H);
            if island.unhooking_gloves {
                island.unhooking_gloves = collision::unhook(&mut c);
            }
            for (i, grip) in island.grips.iter_mut().enumerate() {
                grip.pull(b, i, &c, self.elapsed);
            }
            if !island.optics && !island.props.launcher() {
                collision::sling(&mut c, b);
            }
            island.plants.update(&mut c, b);
            let speed = b[..GUN]
                .iter()
                .map(|l| l.body.linear_velocity.length())
                .fold(0., f32::max);
            let fade = ((POWERED - self.elapsed) / 0.15).clamp(0., 1.);
            let motor = (speed * 0.1).min(0.8) * fade;
            // A hand caught mid-transfer can whip around the forearm
            // before the carrier lands. The braced rifle keeps its
            // usual constraints.
            let step = if island.loose_hands {
                solver::Step::LooseHands(motor)
            } else {
                solver::Step::Tick(motor)
            };
            let slipped = solver::step(b, &c, step, &mut island.cache);
            island.plants.release(slipped);
            self.elapsed += H;
            // Dissipate rolling and rocking once the trunk is supported.
            // After a prolonged landing, damp the smaller rebounds too.
            // Free flight and the rifle retain gravity.
            let supported = |i| {
                c.iter()
                    .any(|p| p.a == i && p.b == COUNT && p.normal.y > 0.4 && p.gap < 0.005)
            };
            let landed = supported(CHEST) || supported(SKULL);
            // The carrier can come down across a grounded sleeve or
            // the stock. Those contacts also carry the trunk's weight.
            let braced = c.iter().any(|p| {
                p.b == CHEST
                    && p.friction > 0.
                    && p.normal.y < -0.35
                    && p.gap < 0.005
                    && supported(p.a)
            });
            let settling = self.elapsed > 2. && (landed || supported(SEAT) || braced);
            let landed = landed || (braced && self.elapsed > 1.4);
            let mut free = [false; GUN];
            for j in THIGH {
                let raised = free_shin(b, &c, j + 1);
                free[j + 1] = raised;
                free[j + 2] = raised;
            }
            if landed || settling {
                for (i, l) in b[..GUN].iter_mut().enumerate() {
                    if free[i] {
                        continue;
                    }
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
            if supported(GUN) {
                // A sling and cloth dissipate the last roll on the stock.
                let gun = &mut b[GUN].body;
                gun.angular_velocity *= if settling { 0.68 } else { 0.94 };
                if settling {
                    gun.linear_velocity *= 0.83;
                }
            }
            let resting = b.iter().all(|l| {
                l.body.linear_velocity.length() < 0.15 && l.body.angular_velocity.length() < 1.15
            });
            if resting
                && !free.contains(&true)
                && !island.cache.pushed
                && island
                    .grips
                    .iter()
                    .all(|g| self.elapsed > g.duration.max(POWERED))
                && (0..GUN).any(supported)
                && (supported(GUN) || c.iter().any(|p| p.a == GUN && p.gap < 0.005))
            {
                island.quiet += H;
                if island.quiet >= SLEEP {
                    // The last solve may have carried the final support
                    // off an edge. A taut sling is not a resting surface.
                    let rest = contacts(b, &island.shapes, map, base, island.released, 0.);
                    if !rest
                        .iter()
                        .any(|p| p.a != GUN && p.b == COUNT && p.normal.y > 0.4 && p.gap < 0.005)
                        || !rest.iter().any(|p| {
                            p.a == GUN && p.gap < 0.005 && (p.b != COUNT || p.normal.y > 0.4)
                        })
                    {
                        island.quiet = 0.;
                        continue;
                    }
                    island.sleep = Some(collision::Sleep::new(map, base, b, &island.shapes));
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
        let island = self.island.as_ref().unwrap();
        let mut d = drivers(&island.links);
        d.fingers = island.grips.each_ref().map(|g| g.curl(self.elapsed));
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

    pub(in crate::client::kit) fn has_optics(&self) -> bool {
        self.island.as_ref().is_some_and(|island| island.optics)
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
