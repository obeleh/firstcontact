//! One isolated Avian island per death. Use reduced coordinates so no
//! amount of contact or motor impulse can pull a socket apart. Linear
//! and angular velocities live on the Avian solver bodies between steps.
use super::{rig::*, *};
use avian3d::dynamics::solver::{
    contact::ContactNormalPart, softness_parameters::SoftnessCoefficients,
};

// Two free bodies (chest and rifle), spine, neck, four ball/hinge/ball chains.
const N: usize = 2 * 6 + 2 * 3 + 4 * 7;
type Row = [f32; N];

#[derive(Default, Clone, Copy)]
struct Axis {
    linear: Vec3,
    angular: Vec3,
    origin: Vec3,
}

impl Axis {
    fn at(self, p: Vec3) -> Vec3 {
        self.linear + self.angular.cross(p - self.origin)
    }
}

// Each link is influenced only by the joints on its path to the root.
struct Tree {
    axes: [Axis; N],
    path: [u64; COUNT],
    start: [usize; COUNT],
}

fn each(mut bits: u64) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        if bits == 0 {
            return None;
        }
        let n = bits.trailing_zeros();
        bits &= bits - 1;
        Some(n as usize)
    })
}

impl Tree {
    fn new(b: &RigBodies) -> Self {
        let mut tree = Self {
            axes: [Axis::default(); N],
            path: [0; COUNT],
            start: [0; COUNT],
        };
        let mut n = 0;
        for (i, l) in b.iter().enumerate() {
            tree.start[i] = n;
            tree.path[i] = tree.path[l.parent];
            let mut add = |linear, angular| {
                tree.axes[n] = Axis {
                    linear,
                    angular,
                    origin: l.at.translation,
                };
                tree.path[i] |= 1 << n;
                n += 1;
            };
            if l.joint == Joint::Free {
                for axis in Vec3::AXES {
                    add(axis, Vec3::ZERO);
                }
                for axis in Vec3::AXES {
                    add(Vec3::ZERO, axis);
                }
            } else {
                // Differentiate the actual swing/twist chart. Its axes need
                // not be perpendicular (notably at the shoulder).
                let parent = b[l.parent].at.rotation;
                for axis in Vec3::AXES {
                    let dq = axis * 0.001;
                    let turn = l.joint.rotation(l.q + dq) * l.joint.rotation(l.q - dq).inverse();
                    add(Vec3::ZERO, parent * (turn.xyz() * 1000.));
                    if l.joint.hinge() {
                        break;
                    }
                }
            }
        }
        debug_assert_eq!(n, N);
        tree
    }

    // A landing can add the trunk, shoulder, elbow and wrist speeds
    // in the same direction. Oppose the excess at the hand through
    // the whole articulated mass, while contacts and stops can react.
    fn brake_hand(&self, wrist: usize, mass: &Mass, v: &mut Row) {
        let path = self.path[wrist];
        let spin: Vec3 = each(path).map(|j| self.axes[j].angular * v[j]).sum();
        // Leave room for finite rotation over the 120 Hz step.
        let limit = limits::RATE * 0.96;
        let rate = spin.length();
        if rate <= limit {
            return;
        }
        let mut row = [0.; N];
        let axis = spin / rate;
        for j in each(path) {
            row[j] = self.axes[j].angular.dot(axis);
        }
        let response = mass.solve(row);
        apply(v, &response, (limit - rate) / dot(&row, &response));
    }

    fn row(&self, a: usize, b: usize, p: Vec3, axis: Vec3) -> Row {
        let mut row = [0.; N];
        let other = self.path.get(b).copied().unwrap_or(0);
        // Shared ancestors move both sides of a contact identically.
        for j in each(self.path[a] ^ other) {
            let v = axis.dot(self.axes[j].at(p));
            row[j] = if other & (1 << j) == 0 { v } else { -v };
        }
        row
    }
}

// Symmetric articulated mass matrix J' M J. Factor from the leaves
// inwards so unrelated limbs stay independent. The same factor solves
// the free velocity, every joint stop and each contact impulse.
struct Mass {
    m: [Row; N],
    path: [u64; N],
}

impl Mass {
    fn factor(&mut self) {
        for k in (0..N).rev() {
            let inv = self.m[k][k].recip();
            self.m[k][k] = inv;
            for i in each(self.path[k]) {
                let v = self.m[k][i] * inv;
                for j in each(self.path[i] | 1 << i) {
                    self.m[i][j] -= v * self.m[k][j];
                }
            }
            for i in each(self.path[k]) {
                self.m[k][i] *= inv;
            }
        }
    }

    fn solve(&self, mut v: Row) -> Row {
        for i in (0..N).rev() {
            if v[i] == 0. {
                continue;
            }
            for j in each(self.path[i]) {
                v[j] -= self.m[i][j] * v[i];
            }
        }
        for i in 0..N {
            v[i] *= self.m[i][i];
            for j in each(self.path[i]) {
                v[i] -= self.m[i][j] * v[j];
            }
        }
        v
    }
}

fn dot(a: &Row, b: &Row) -> f32 {
    let mut sum = Vec4::ZERO;
    for (a, b) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
        sum += Vec4::from_slice(a) * Vec4::from_slice(b);
    }
    sum.element_sum() + a[N - 2] * b[N - 2] + a[N - 1] * b[N - 1]
}

fn apply(v: &mut Row, response: &Row, impulse: f32) {
    for k in 0..N {
        v[k] += response[k] * impulse;
    }
}

struct Stop {
    axis: usize,
    min: f32,
    max: f32,
    response: Option<Row>,
    impulse: f32,
}

impl Stop {
    fn solve(&mut self, m: &Mass, v: &mut Row) {
        let i = self.axis;
        if self.impulse == 0. && (self.min..=self.max).contains(&v[i]) {
            return;
        }
        let r = self.response.get_or_insert_with(|| {
            let mut row = [0.; N];
            row[i] = 1.;
            m.solve(row)
        });
        let free = v[i] - r[i] * self.impulse;
        let next = (free.clamp(self.min, self.max) - free) / r[i];
        apply(v, r, next - self.impulse);
        self.impulse = next;
    }
}

// Match in the fixed island frame. Two points of the same sole on
// the same floor share a normal, so require nearby positions as well.
// Only reuse a feature once and only across consecutive physics steps.
struct Feature {
    pair: (usize, usize),
    point: Vec3,
    normal: Vec3,
    impulse: f32,
}

#[derive(Default)]
pub(super) struct Cache {
    features: Vec<Feature>,
    woke: bool,
    pub pushed: bool,
    #[cfg(test)]
    pub iterations: usize,
    #[cfg(test)]
    pub ratio: f32,
    #[cfg(test)]
    pub warm: usize,
}

impl Cache {
    pub fn after_wake() -> Self {
        Self {
            woke: true,
            ..Default::default()
        }
    }
}

struct Constraint<'a> {
    contact: &'a Contact,
    slipped: bool,
    row: [Row; 3],
    response: [Row; 3],
    normal: ContactNormalPart,
    tangent_mass: Mat2,
    shear: Vec2,
    gap: f32,
    friction: f32,
    anchor: Option<Vec2>,
}

impl<'a> Constraint<'a> {
    fn new(c: &'a Contact, tree: &Tree, m: &Mass, fit: bool) -> Option<Self> {
        let (u, w) = c.normal.any_orthonormal_pair();
        let at = c.plant.map_or(c.point, |p| p.0);
        // The fit has no friction. Skip two articulated mass solves
        // per contact on each of the initial projection passes.
        let mut row = [[0.; N]; 3];
        let mut response = [[0.; N]; 3];
        row[0] = tree.row(c.a, c.b, c.point, c.normal);
        response[0] = m.solve(row[0]);
        if !fit {
            row[1] = tree.row(c.a, c.b, at, u);
            row[2] = tree.row(c.a, c.b, at, w);
            response[1] = m.solve(row[1]);
            response[2] = m.solve(row[2]);
        }
        let k = |i: usize, j: usize| dot(&row[i], &response[j]);
        if k(0, 0) < 1e-6 {
            return None;
        }
        let tangent = Mat2::from_cols(
            vec2(k(1, 1) + 0.0001, k(1, 2)),
            vec2(k(2, 1), k(2, 2) + 0.0001),
        );
        Some(Self {
            contact: c,
            slipped: false,
            normal: ContactNormalPart {
                effective_mass: k(0, 0).recip(),
                impulse: 0.,
                total_impulse: 0.,
                softness: SoftnessCoefficients {
                    bias: if fit { 0.92 / H } else { 0.35 / H },
                    mass_scale: 1.,
                    impulse_scale: 0.,
                },
            },
            row,
            response,
            tangent_mass: tangent.inverse(),
            shear: Vec2::ZERO,
            gap: c.gap,
            friction: c.friction,
            anchor: c.plant.map(|(_, v)| vec2(u.dot(v), w.dot(v))),
        })
    }

    fn warm_start(&mut self, cache: &mut Cache, v: &mut Row) {
        let c = self.contact;
        if c.friction == 0. || self.gap > 0.001 {
            return;
        }
        let vn = dot(&self.row[0], v);
        if !(-0.3..0.).contains(&vn) {
            return;
        }
        let Some(old) = cache.features.iter_mut().find(|f| {
            f.impulse > 0.
                && f.pair == (c.a, c.b)
                && f.normal.dot(c.normal) > 0.995
                && f.point.distance_squared(c.point) < 0.004 * 0.004
        }) else {
            return;
        };
        // Never reverse the approaching velocity. Seed the accumulator
        // too, so the solver can retract the entire impulse if needed.
        let kick = (0.5 * old.impulse)
            .min(0.5)
            .min(-vn * self.normal.effective_mass);
        self.normal.impulse = kick;
        apply(v, &self.response[0], kick);
        old.impulse = 0.;
        #[cfg(test)]
        {
            cache.warm += 1;
        }
    }

    fn solve(&mut self, v: &mut Row, fit: bool) {
        // Contact coordinates: X is the normal. Avian also handles
        // speculative contacts before fast toes and muzzles hit a wall.
        let speed = dot(&self.row[0], v);
        let impulse = self.normal.solve_impulse::<true>(
            self.gap,
            Vec3::X * speed,
            Vec3::X,
            if fit { 13. } else { 1.8 },
            H,
        );
        apply(v, &self.response[0], impulse);
        if fit {
            return;
        }
        let slip = vec2(dot(&self.row[1], v), dot(&self.row[2], v));
        let target = self.anchor.unwrap_or_default();
        let wanted = self.shear - self.tangent_mass * (slip - target);
        // The pad's material point can lie between the supporting
        // rails. Model the compressed sole/knee pad inside the 3 mm
        // contact skin as a finite spring in parallel with hard contact.
        // Its shear allowance vanishes at lift-off. A saturated anchor
        // must not pull back to its old position on the following step.
        let compression = if self.anchor.is_some() {
            (collision::SKIN - self.gap).clamp(0., collision::SKIN)
        } else {
            0.
        };
        let limit = self.friction * (self.normal.impulse + compression * (1_600_000. * H));
        self.slipped = self.anchor.is_some() && wanted.length_squared() > limit * limit;
        let next = wanted.clamp_length_max(limit);
        apply(v, &self.response[1], next.x - self.shear.x);
        apply(v, &self.response[2], next.y - self.shear.y);
        self.shear = next;
    }
}

// Match the last powered pose, including any contact lost when a
// forearm or hip reached its anatomical stop on entry to the island.
pub(super) struct Recovery {
    pub ankles: [Vec3; 2],
    pub palms: [Vec3; 2],
    pub elbows: Option<[Vec3; 2]>,
}

#[derive(Clone, Copy)]
pub(super) enum Step<'a> {
    // Match the visible joints when a drawn pose exists. A synthetic
    // start has no preceding frame and can anticipate the first tick.
    Handoff { recovery: Option<&'a Recovery> },
    Spawn,
    Tick(f32),
    LooseHands(f32),
}

pub(super) fn step(
    b: &mut RigBodies,
    contacts: &[Contact],
    step: Step<'_>,
    cache: &mut Cache,
) -> u32 {
    let (project, strength) = match step {
        Step::Tick(motor) | Step::LooseHands(motor) => (false, motor),
        _ => (true, 0.),
    };
    // Only redistribute an arm/carrier overlap. Loading an already
    // seated arm changes the balance of a foot-only correction and can
    // leave the staggered stance braced on the helmet after the catch.
    let arm_overlap = matches!(step, Step::Handoff { .. })
        && contacts
            .iter()
            .any(|c| c.b == CHEST && (ARM[0]..GUN).contains(&c.a) && c.gap < -collision::SKIN);
    let tree = Tree::new(b);
    let mut mass = Mass {
        m: [[0.; N]; N],
        path: [0; N],
    };
    let mut momentum = [0.; N];
    let mut stops = Vec::with_capacity(N);
    for (i, l) in b.iter().enumerate() {
        let r = Mat3::from_quat(l.at.rotation);
        let inertia = r * l.inertia * r.transpose();
        // On the handoff the objective is displacement, not momentum.
        // Penalize moving the ankle socket when a tread edge is buried.
        // On a deeply folded leg keep the knee in the fit too, otherwise
        // a straight ankle target can flick the knee out by 15 cm.
        let (centre, weight) = match (project, l.joint) {
            (true, Joint::Ankle) if matches!(step, Step::Handoff { recovery: Some(_) }) => {
                (l.at.translation, 140.)
            }
            (true, Joint::Ankle) => {
                let depth = contacts
                    .iter()
                    .filter(|c| c.a == i && c.b == COUNT)
                    .map(|c| -c.gap)
                    .fold(0., f32::max);
                let deep = ((depth - 0.02) / 0.025).clamp(0., 1.);
                (l.at.translation, 28. + 112. * deep)
            }
            // Preserve the bend as well as the end of each visible
            // chain. Otherwise most of a shoulder overlap comes out of
            // the light forearm, or the knee swings around a buried toe.
            (true, Joint::Knee) if l.q.x > 1.8 => (
                l.at.translation,
                if matches!(step, Step::Handoff { .. }) {
                    48.
                } else {
                    18.
                },
            ),
            (true, Joint::Elbow(_)) if matches!(step, Step::Handoff { recovery: Some(r) } if r.elbows.is_some()) => {
                (l.at.translation, 28.)
            }
            (true, Joint::Elbow(_)) if arm_overlap => (l.at.translation, 8.),
            // A second impact during recovery must not undo the
            // powered grip. Minimize displacement at the palm contact
            // itself. These are fit weights, never dynamic masses.
            (true, Joint::Wrist(side)) if matches!(step, Step::Handoff { recovery: Some(_) }) => (
                l.at.translation - skeleton::wrist(side, Vec3::ZERO, l.at.rotation),
                96.,
            ),
            (true, Joint::Wrist(_)) if arm_overlap => (l.at.translation, 3.),
            (true, Joint::Wrist(_)) => (l.at.translation, 1.),
            _ => (l.centre(), l.mass),
        };
        let (p, spin) = if project {
            // Solve contact displacement along with penetration. Only
            // this projection uses the targets, leaving momentum intact.
            let goal = match (step, l.joint) {
                (Step::Handoff { recovery: Some(r) }, Joint::Ankle) => {
                    r.ankles[usize::from(i == THIGH[1] + 2)]
                }
                (Step::Handoff { recovery: Some(r) }, Joint::Elbow(s)) => {
                    r.elbows.map_or(centre, |e| e[usize::from(s > 0.)])
                }
                (Step::Handoff { recovery: Some(r) }, Joint::Wrist(s)) => {
                    r.palms[usize::from(s > 0.)]
                }
                _ => centre,
            };
            (weight * (goal - centre) / H, Vec3::ZERO)
        } else {
            (
                weight * (l.body.linear_velocity + Vec3::NEG_Y * (9.81 * H)),
                inertia * l.body.angular_velocity * (1. - H * 0.9),
            )
        };
        for j in each(tree.path[i]) {
            let a = tree.axes[j];
            let linear = a.at(centre);
            momentum[j] += linear.dot(p) + a.angular.dot(spin);
            let angular = inertia * a.angular;
            mass.path[j] = tree.path[i] & ((1 << j) - 1);
            for k in each(mass.path[j] | 1 << j) {
                let c = tree.axes[k];
                mass.m[j][k] += weight * linear.dot(c.at(centre)) + angular.dot(c.angular);
            }
        }
        if l.joint == Joint::Free {
            continue;
        }
        let (lo, hi) = l.joint.bounds();
        let (stiffness, drag) = match l.joint {
            Joint::Waist => (1450., 7.),
            Joint::Neck => (115., 0.55),
            Joint::Hip(_) => (800., 2.8),
            Joint::Knee => (420., 2.2),
            Joint::Shoulder(_) => (420., 0.85),
            Joint::Elbow(_) => (160., 0.42),
            Joint::Ankle => (60., 0.34),
            _ => (20., 0.08),
        };
        // Implicit PD motor, fading to passive joint friction.
        let k = stiffness * strength;
        // A stiff boot resists the fast toe-up rebound even after
        // the powered catch has faded.
        let damping = drag * (1. + strength * 25.) + if l.joint == Joint::Ankle { 1.1 } else { 0. };
        // The pad and clothing dissipate energy as a loose leg folds
        // on impact. Brake only closing motion so the heel cannot fly
        // over centre and wedge against the thigh. At rest there is
        // no extension torque: gravity must bring the boot down.
        let folding = l.joint == Joint::Knee
            && !project
            && strength == 0.
            && free_shin(b, contacts, i)
            && (b[l.parent].at.rotation * Vec3::NEG_X)
                .dot(l.body.angular_velocity - b[l.parent].body.angular_velocity)
                > 0.;
        let damping = if folding { damping + 10. } else { damping };
        for a in 0..if l.joint.hinge() { 1 } else { 3 } {
            let j = tree.start[i] + a;
            if l.joint == Joint::Neck && !project {
                // Passive resistance from the collar continues after
                // the motor shuts off. Yaw stays freer than roll.
                let stiffness = [4., 14., 18.][a];
                mass.m[j][j] += H * (1.6 + H * stiffness);
                momentum[j] -= H * stiffness * l.q[a];
            }
            mass.m[j][j] += H * (damping + H * k);
            momentum[j] += H * k * (l.target[a] - l.q[a]);
            // The hand brake can transfer rotation to the elbow. Leave
            // room for the 18 mm sleeve point, which amplifies the
            // visible bend rate by up to a fifth as the arm straightens.
            let fraction = match l.joint {
                Joint::Elbow(_) if matches!(step, Step::LooseHands(_)) => 0.82,
                j if j.hinge() => 0.98,
                _ => 0.56,
            };
            let speed = if project { 72. } else { limits::RATE } * fraction;
            stops.push(Stop {
                axis: j,
                min: ((lo[a] - l.q[a]) / H).max(-speed),
                max: ((hi[a] - l.q[a]) / H).min(speed),
                response: None,
                impulse: 0.,
            });
        }
    }
    mass.factor();
    let mut v = mass.solve(momentum);
    let mut constraints: Vec<_> = contacts
        .iter()
        .filter_map(|c| Constraint::new(c, &tree, &mass, project))
        .collect();
    #[cfg(test)]
    {
        cache.warm = 0;
        let masses = constraints.iter().map(|c| c.normal.effective_mass);
        let smallest = masses.clone().fold(f32::INFINITY, f32::min);
        cache.ratio = masses.fold(0., f32::max) / smallest;
    }
    let grounded_after_wake = cache.woke
        && contacts
            .iter()
            .any(|c| c.a != GUN && c.b == COUNT && c.normal.y > 0.4 && c.gap < 0.005);
    if !project {
        for c in &mut constraints {
            // After sleep the world can move into a stationary limb
            // between frames. Separate the intrusion with the positional
            // pass below rather than feeding it back as launch velocity.
            if grounded_after_wake && c.contact.b == COUNT && c.contact.normal.y.abs() < 0.4 {
                c.gap = c.gap.max(0.);
            }
            c.warm_start(cache, &mut v);
        }
    }
    for iteration in 0..90 {
        #[cfg(test)]
        {
            cache.iterations = iteration + 1;
        }
        let old = v;
        for c in &mut constraints {
            c.solve(&mut v, project);
        }
        if matches!(step, Step::LooseHands(_)) {
            for j in ARM {
                tree.brake_hand(j + 2, &mass, &mut v);
            }
        }
        for s in &mut stops {
            s.solve(&mass, &mut v);
        }
        if iteration % 4 == 3 && v.iter().zip(old).all(|(a, b)| (a - b).abs() < 0.0007) {
            break;
        }
    }
    for s in &stops {
        v[s.axis] = v[s.axis].clamp(s.min, s.max);
    }

    // Resolve any residual normal error left by the finite iteration
    // budget at a hard landing. Move each free root only as far as
    // necessary; all joint angles and velocities stay constrained.
    // Below one tick of gravity the carrier has little momentum left
    // to transfer to the sling once supported.
    let settled = b[CHEST].body.linear_velocity.length() < 9.81 * H;
    let previous = std::array::from_fn::<_, COUNT, _>(|i| b[i].at);
    for i in 0..COUNT {
        let n = tree.start[i];
        let mut speed = Vec3::from_slice(&v[n..]);
        let parent = b[b[i].parent].at;
        let l = &mut b[i];
        let at = l.at;
        let centre = l.centre();
        if l.joint == Joint::Free {
            l.at.translation += H * speed;
            let turn = Vec3::from_slice(&v[n + 3..]).clamp_length_max(38.);
            l.at.rotation = (Quat::from_scaled_axis(turn * H) * at.rotation).normalize();
        } else {
            if l.joint.hinge() {
                speed = Vec3::X * speed.x;
            }
            let (lo, hi) = l.joint.bounds();
            let next = (l.q + H * speed).clamp(lo, hi);
            let delta = l.joint.rotation(next) * l.joint.rotation(l.q).inverse();
            let angle = delta.xyz().length() * 2.;
            l.q = if project {
                next
            } else {
                l.q.lerp(next, (limits::RATE * H * 0.99 / angle).min(1.))
                    .clamp(lo, hi)
            };
            l.place(parent);
        }
        if project {
            continue;
        }
        l.body.linear_velocity = (l.centre() - centre) / H;
        if i == GUN
            && strength == 0.
            && settled
            && contacts.iter().any(|c| {
                c.a == CHEST && c.b == COUNT && c.normal.y > 0.4 && c.gap < collision::SKIN
            })
        {
            // The solver gives the socket velocity. A finite rotation
            // of the offset mass centre produces a chord, not the
            // tangent used by the mass matrix. Do not feed that error
            // back through the sling when it exceeds the energy of
            // falling through one contact skin.
            let turn = Vec3::from_slice(&v[n + 3..]).clamp_length_max(38.);
            let linear = speed + turn.cross(centre - at.translation);
            let extra = (l.body.linear_velocity.length_squared() - linear.length_squared()) * 0.5;
            if extra > 9.81 * collision::SKIN {
                l.body.linear_velocity = linear;
            }
        }
        l.body.angular_velocity = (l.at.rotation * at.rotation.inverse()).to_scaled_axis() / H;
    }
    if project {
        return 0;
    }
    let mut slipped = 0;
    cache.features.clear();
    for c in &constraints {
        let p = c.contact;
        if c.slipped {
            slipped |= 1 << p.a;
        }
        if p.friction > 0. && p.gap <= 0.001 && c.normal.impulse > 0. {
            cache.features.push(Feature {
                pair: (p.a, p.b),
                point: p.point,
                normal: p.normal,
                impulse: c.normal.impulse,
            });
        }
    }
    let separate = |gun: bool, mut offset: Vec3| {
        for c in contacts
            .iter()
            .filter(|c| c.b == COUNT && (c.a == GUN) == gun)
        {
            let old = previous[c.a];
            let movement = b[c.a]
                .at
                .transform_point(old.rotation.inverse() * (c.point - old.translation))
                - c.point;
            let gap = c.gap + c.normal.dot(movement + offset);
            if gap < -0.002 {
                offset -= c.normal * (gap + 0.002);
            }
        }
        offset
    };
    let mut body = separate(false, Vec3::ZERO);
    let mut gun = separate(true, Vec3::ZERO);
    const PUSH: f32 = 0.0005;
    if grounded_after_wake
        && body.xz().length_squared().max(gun.xz().length_squared()) > PUSH * PUSH
    {
        // A door can wedge a grounded rifle under the carrier. Solving
        // the two displacements independently would drive the stock into
        // the arm, then lift the trunk when the solver corrects the
        // overlap on the next tick. Share the horizontal correction
        // only when it would load the stock or tighten the sling.
        if contacts
            .iter()
            .any(|c| c.a == GUN && c.b != COUNT && c.gap.max(0.) + c.normal.dot(gun - body) < 0.)
        {
            gun = separate(true, body.with_y(gun.y));
            body = separate(false, gun.with_y(body.y));
        }
        if body.xz().length_squared() > PUSH * PUSH {
            slipped = u32::MAX;
        }
    }
    for l in &mut b[..GUN] {
        l.at.translation += body;
    }
    b[GUN].at.translation += gun;
    // Projection does not appear in velocity. A door can still be
    // pushing a quiet island, so do not freeze it during the slide.
    cache.pushed = body.length_squared().max(gun.length_squared()) > PUSH * PUSH;
    slipped
}
