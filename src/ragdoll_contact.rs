//! Collision shapes live in the same link frames as the kit. No gameplay
//! colliders are added to the map or to the authoritative shot query.
use super::{rig::*, *};
use crate::skeleton as sk;
use avian3d::{collision::collider::contact_query::contact, prelude::Collider};

#[derive(Clone)]
pub(super) struct Shape {
    pub link: usize,
    pub ends: [Vec3; 2],
    pub radius: f32,
    capsule: Collider,
}

pub(super) struct Contact {
    pub a: usize,
    pub b: usize,
    pub point: Vec3,
    pub normal: Vec3,
    pub gap: f32,
    pub friction: f32,
    pub plant: Option<(Vec3, Vec3)>,
}

impl Shape {
    pub(super) fn new(link: usize, a: Vec3, z: Vec3, radius: f32) -> Self {
        let capsule = if a == z {
            Collider::sphere(radius)
        } else {
            Collider::capsule_endpoints(radius, a, z)
        };
        Self {
            link,
            ends: [a, z],
            radius,
            capsule,
        }
    }
}

// Build the rigid kit once for the whole batch. Avian Collider clones
// share the underlying Parry shape. Limb lengths still come from the
// individual pose, including any stride stretch.
static TRUNK: std::sync::LazyLock<Vec<Shape>> = std::sync::LazyLock::new(|| {
    let mut shapes = Vec::new();
    let mut add = |link, a, z, radius| shapes.push(Shape::new(link, a, z, radius));
    // Damage capsule centres and radii from Body::visit_local, with
    // extra support for the plate carrier, pack and the helmet shell.
    add(SEAT, vec3(-0.071, 0.02, 0.), vec3(0.071, 0.02, 0.), 0.118);
    add(
        CHEST,
        vec3(-0.064, 0.182, 0.),
        vec3(0.064, 0.182, 0.),
        0.113,
    );
    add(CHEST, vec3(-0.066, 0.36, 0.), vec3(0.066, 0.36, 0.), 0.138);
    // torso.glb in the chest frame. Separate the front pouches from
    // the higher plate, and support both corners of the radio pack.
    // A single spine capsule lets a sleeve sweep behind the webbing
    // and leaves the pack buried up to its handle on a backward fall.
    add(
        CHEST,
        vec3(-0.094, 0.224, -0.163),
        vec3(0.094, 0.224, -0.163),
        0.079,
    );
    add(
        CHEST,
        vec3(-0.08, 0.397, -0.149),
        vec3(0.08, 0.397, -0.149),
        0.074,
    );
    add(
        CHEST,
        vec3(-0.066, 0.311, -0.144),
        vec3(0.066, 0.311, -0.144),
        0.065,
    );
    for side in SIDES {
        let x = 0.085 * side;
        add(
            CHEST,
            vec3(side * 0.108, 0.29, -0.144),
            vec3(side * 0.108, 0.418, -0.144),
            0.068,
        );
        add(CHEST, vec3(x, 0.242, 0.19), vec3(x, 0.35, 0.19), 0.084);
        add(
            CHEST,
            vec3(side * 0.124, 0.236, 0.089),
            vec3(side * 0.124, 0.36, 0.089),
            0.059,
        );
    }
    add(CHEST, vec3(0., 0.23, 0.19), vec3(0., 0.354, 0.19), 0.079);
    // Radio, carry handle and the fixed socket under the flexible
    // antenna. The two whip segments bend in spring_chain on impact.
    add(
        CHEST,
        vec3(-0.098, 0.399, 0.172),
        vec3(0.074, 0.399, 0.172),
        0.067,
    );
    add(
        SKULL,
        vec3(0., 0.622, -0.035) - neck(),
        vec3(0., 0.719, -0.03) - neck(),
        0.133,
    );
    shapes
});

/// Live carry uses the same plate, pouches, pack and radio as takeover.
pub(in crate::client::kit) fn chest_capsules() -> impl Iterator<Item = ([Vec3; 2], f32)> {
    TRUNK
        .iter()
        .filter(|s| s.link == CHEST)
        .map(|s| (s.ends, s.radius))
}

// Same dimensions for the local link shapes and a posed sleeve in the
// sling solver. The shoulder end starts beyond the clavicle.
const UPPER_START: f32 = 0.06;
const UPPER_RADIUS: f32 = 0.072;
const FORE_RADIUS: f32 = 0.058;

pub(in crate::client::kit) fn arm_capsules(
    [shoulder, elbow, wrist]: [Vec3; 3],
) -> [([Vec3; 2], f32); 2] {
    let start = shoulder.lerp(elbow, UPPER_START / sk::UPPER_ARM);
    [
        ([start, elbow], UPPER_RADIUS),
        ([elbow, wrist], FORE_RADIUS),
    ]
}

pub(super) fn shapes(b: &RigBodies, optics: bool) -> Vec<Shape> {
    let mut shapes = Vec::with_capacity(TRUNK.len() + 26);
    shapes.extend_from_slice(&TRUNK);
    let mut add = |link, a, z, radius| shapes.push(Shape::new(link, a, z, radius));
    let bones = sk::solve(&drivers(b));
    for (i, s) in SIDES.into_iter().enumerate() {
        let j = THIGH[i];
        let knee = b[j + 1].socket;
        add(j, knee * 0.16, knee * 0.93, 0.083);
        add(j + 1, vec3(0., 0., -0.013), b[j + 2].socket * 0.87, 0.068);
        // Heel and toe cap, including the sole outside the hit capsule.
        let boot = Quat::from_rotation_y(-s * 0.08);
        // A narrow ankle capsule alone misses the corners of the tread.
        // Padded rails at the extents of shin.glb (sole -66 mm,
        // capped toe -237 mm and heel +84 mm).
        add(
            j + 2,
            boot * vec3(0., 0.002, 0.023),
            boot * vec3(0., -0.007, -0.177),
            0.059,
        );
        for sign in [-1., 1.] {
            let x = sign * 0.054;
            add(
                j + 2,
                boot * vec3(x, -0.055, 0.058),
                boot * vec3(x, -0.055, -0.205),
                0.014,
            );
            let x = sign * 0.014;
            add(
                j + 2,
                boot * vec3(x, -0.045, 0.062),
                boot * vec3(x, -0.045, -0.217),
                0.023,
            );
        }

        let j = ARM[i];
        add(
            j,
            Vec3::X * s * UPPER_START,
            Vec3::X * s * sk::UPPER_ARM,
            UPPER_RADIUS,
        );
        add(j + 1, Vec3::ZERO, Vec3::X * s * sk::FOREARM, FORE_RADIUS);
        let wrist = &b[j + 2];
        let local = |p| wrist.at.rotation.inverse() * (p - wrist.at.translation);
        let [index, pinky, middle] = [
            [sk::FINGER2_3_L, sk::FINGER5_3_L, sk::FINGER3_3_L],
            [sk::FINGER2_3_R, sk::FINGER5_3_R, sk::FINGER3_3_R],
        ][i];
        let tip = |k: usize| local(bones[k].transform_point(sk::BONES[k].tail - sk::BONES[k].head));
        add(j + 2, sk::forearm(s) * 0.03, tip(middle) * 0.78, 0.049);
        add(j + 2, tip(index), tip(pinky), 0.025);
        let thumb = [sk::FINGER1_3_L, sk::FINGER1_3_R][i];
        add(j + 2, tip(thumb), tip(middle), 0.018);
    }
    if optics {
        // binoculars::parts, from the rubber eyecups to the objective bells.
        for x in [-0.034, 0.034] {
            add(GUN, vec3(x, 0., -0.03), vec3(x, 0., -0.119), 0.031);
        }
        return shapes;
    }
    add(
        GUN,
        vec3(0., -0.079, -0.045),
        vec3(0., -0.079, -0.90),
        0.047,
    );
    add(GUN, vec3(0., -0.21, -0.40), vec3(0., 0.005, -0.36), 0.043);
    shapes
}

pub(super) fn separation(a: &Shape, b: &Shape, links: &RigBodies) -> (Vec3, Vec3, f32) {
    use avian3d::parry::{
        math::Pose, query::details::closest_points_segment_segment_with_locations, shape::Segment,
    };
    let axis = |s: &Shape, other: usize| {
        let [mut p, q] = s.ends.map(|v| links[s.link].at.transform_point(v));
        // A shoulder and a hip share volume with the trunk at the socket.
        // Test the distal half against the trunk, and the full capsule
        // against the rest of the world.
        if (ARM.contains(&s.link) || THIGH.contains(&s.link)) && matches!(other, CHEST | SEAT) {
            p = p.lerp(q, 0.52);
        }
        Segment::new(p.into(), q.into())
    };
    let (u, v) = (axis(a, b.link), axis(b, a.link));
    let (x, y) = closest_points_segment_segment_with_locations(&Pose::IDENTITY, &u, &v);
    let p: Vec3 = u.point_at(&x).into();
    let q: Vec3 = v.point_at(&y).into();
    let n = (p - q).normalize_or(Vec3::Y);
    (p - n * a.radius, n, p.distance(q) - a.radius - b.radius)
}

pub(super) fn collide(a: usize, z: usize, b: &RigBodies) -> bool {
    if a == z {
        return false;
    }
    if b[a].parent == z || b[z].parent == a {
        return (matches!(a, CHEST | SEAT) || matches!(z, CHEST | SEAT))
            && (ARM.contains(&a) || ARM.contains(&z) || THIGH.contains(&a) || THIGH.contains(&z));
    }
    true
}

pub(super) const SKIN: f32 = 0.003;
const PREDICT: f32 = 0.065;

// Pulling the pin nests the hooked index in the other glove and the
// sleeves against the carrier. The slack-hand capsules are wider than
// that fitted grip. Resolve at most a skin depth per pass until the
// hands separate. Keep all world and prop contacts at their full depth.
pub(super) fn unhook(contacts: &mut [Contact]) -> bool {
    let gloves = |p: &Contact| p.a == ARM[1] + 2 && p.b == ARM[0] + 2;
    if !contacts.iter().any(|p| gloves(p) && p.gap < 0.) {
        return false;
    }
    for p in contacts {
        if gloves(p) || (p.b == CHEST && (ARM[0]..GUN).contains(&p.a)) {
            p.gap = p.gap.max(-SKIN);
        }
    }
    true
}

pub(super) fn sling(out: &mut Vec<Contact>, b: &RigBodies) {
    let point = b[GUN].centre();
    let delta = b[CHEST].centre() - point;
    // Reserve one centimetre for curvature over the finite step.
    let gap = SLING - 0.01 - delta.length();
    if gap < 0.15 {
        out.push(Contact {
            a: GUN,
            b: CHEST,
            point,
            normal: delta.normalize(),
            gap,
            friction: 0.,
            plant: None,
        });
    }
}

// Use a zero prediction horizon when fitting a drawn pose. Otherwise
// incoming impact velocity can move the wrist before the first tick.
pub(super) fn contacts(
    b: &RigBodies,
    shapes: &[Shape],
    map: &Range,
    base: Transform,
    released: u32,
    dt: f32,
) -> Vec<Contact> {
    let mut out = Vec::new();
    let inv = base.rotation.inverse();
    let mut nearby = Vec::new();
    let grid = map.6.grid(&map.0);
    let mut bounds = Vec::with_capacity(shapes.len());
    for (k, s) in shapes.iter().enumerate() {
        let a = s.link;
        let at = b[a].at;
        let [p, q] = s.ends.map(|v| at.transform_point(v));
        let pad = Vec3::splat(s.radius);
        let (lo, hi) = (p.min(q) - pad, p.max(q) + pad);
        for (z, &(min, max)) in shapes[..k].iter().zip(&bounds) {
            if (hi + PREDICT).cmplt(min).any()
                || (lo - PREDICT).cmpgt(max).any()
                || !collide(a, z.link, b)
            {
                continue;
            }
            // A firing grip initially overlaps the stock. Allow the
            // fingers to open before enabling rifle/sleeve contact.
            let tucked = a == GUN && (released & (1 << z.link)) == 0;
            if tucked && (released == 0 || !matches!(z.link, SKULL | CHEST)) {
                continue;
            }
            // Query the medial segments directly. Support-mapped capsule
            // contacts can give discontinuous depths at parallel axes.
            let (point, mut normal, mut gap) = separation(s, z, b);
            if a == GUN && z.link == SKULL {
                gap -= 0.02;
            }
            if tucked && gap < 0. {
                // In the live pose the stock nests inside the carrier
                // proxy. Ease it off the outside of the shoulder instead
                // of letting opposing pouch normals trap it there.
                if z.link == CHEST {
                    normal = b[CHEST].at.rotation * vec3(0.8, 0., -0.6);
                }
                gap = gap.max(-0.006);
            }
            // The open glove must also clear the outer cargo pocket
            // and the cuff. Account for the webbing outside the thigh
            // capsule before the forearm drops past it.
            let glove =
                |i: usize, j: usize| matches!(b[i].joint, Joint::Wrist(_)) && THIGH.contains(&j);
            let gap = if glove(a, z.link) || glove(z.link, a) {
                gap - 0.032
            } else {
                gap
            };
            if gap > PREDICT {
                continue;
            }
            let rel = b[a].body.velocity_at_point(point - b[a].centre())
                - b[z.link].body.velocity_at_point(point - b[z.link].centre());
            // A fast hand can be trapped between the falling vest and
            // the ground. Reserve part of its next step before the wrist
            // reaches the hard contact, while it can still turn away.
            let gap = if z.link == CHEST && matches!(b[a].joint, Joint::Wrist(_)) {
                gap - (-rel.dot(normal) * dt * 0.4).clamp(0., 0.009)
            } else {
                gap
            };
            if gap + dt * rel.dot(normal).min(0.) > 0.015 {
                continue;
            }
            out.push(Contact {
                a,
                b: z.link,
                normal,
                point,
                gap: gap - SKIN,
                friction: if a == GUN { 0.06 } else { 0.20 },
                plant: None,
            });
        }
        bounds.push((lo, hi));
        let [x, y] = [p, q].map(|v| base.transform_point(v));
        let margin = s.radius + PREDICT;
        grid.near(
            x.xz().min(y.xz()) - margin,
            x.xz().max(y.xz()) + margin,
            &mut nearby,
        );
        let friction = match b[a].joint {
            Joint::Ankle | Joint::Knee => 1.15,
            Joint::Wrist(_) | Joint::Elbow(_) | Joint::Shoulder(_) => 0.34,
            _ if a == GUN => 0.35,
            _ => 0.82,
        };
        let mut world = |point: Vec3, normal: Vec3, gap: f32| {
            // A hand can accelerate the muzzle into a surface during this step.
            let margin = if a == GUN { PREDICT } else { 0.012 };
            if gap > margin
                && b[a]
                    .body
                    .velocity_at_point(inv * (point - base.translation) - b[a].centre())
                    .dot(inv * normal)
                    * dt
                    > -gap + 0.010
            {
                return;
            }
            out.push(Contact {
                a,
                b: COUNT,
                normal: inv * normal,
                point: inv * (point - base.translation),
                gap: gap - SKIN,
                friction,
                plant: None,
            });
        };
        // Use both ends on a plane: a single deepest point lets a
        // horizontal sole or a rifle rock from end to end.
        for point in [x, y] {
            if let Some((height, n)) = map
                .5
                .terrain
                .as_ref()
                .and_then(|m| m.sample(point.x, point.z))
            {
                let gap = (point.y - height) * n.y - s.radius;
                if gap < PREDICT {
                    world(point - n * s.radius, n, gap);
                }
            }
        }
        let world_at = base * at;
        let mut obstacle = |collider: &Collider, pose: Transform, middle: Option<Vec3>| {
            for end in [Some(x), Some(y), middle].into_iter().flatten() {
                let (on, inside) =
                    collider.project_point(pose.translation, pose.rotation, end, false);
                let dist = end.distance(on);
                if dist < margin && dist > 1e-5 {
                    let normal = (end - on) / dist * if inside { -1. } else { 1. };
                    let point = end - normal * s.radius;
                    world(
                        point,
                        normal,
                        (if inside { -dist } else { dist }) - s.radius,
                    );
                }
            }
        };
        for &idx in &nearby {
            let solid = &map.0[idx as usize];
            let extent = solid.size * 0.5;
            let rel = solid.pose.rotation.inverse() * ((x + y) * 0.5 - solid.pose.translation);
            if !solid.disabled && (rel.abs() - extent).max_element() < margin + p.distance(q) * 0.5
            {
                let local = solid.pose.rotation.inverse();
                let a = local * (x - solid.pose.translation);
                let z = local * (y - solid.pose.translation);
                let middle = closest_interior(a, z, extent).map(|t| x.lerp(y, t));
                obstacle(&solid.collider, solid.pose, middle);
            }
        }
        if let Some(mesh) = &map.5.collision_trimesh {
            // On a triangle seam the deepest point can alternate ends
            // or drop out. Keep both cap contacts, even on a flat mesh.
            obstacle(mesh, Transform::IDENTITY, None);
            // A ridge can also meet the interior of a long shaft.
            if x != y
                && let Ok(Some(c)) = contact(
                    &s.capsule,
                    Vec3::ZERO,
                    world_at.rotation,
                    mesh,
                    -world_at.translation,
                    Quat::IDENTITY,
                    PREDICT,
                )
            {
                let n = -(world_at.rotation * c.local_normal1);
                let point = world_at.transform_point(c.local_point1);
                let axis = point + n * s.radius;
                if axis.distance_squared(x).min(axis.distance_squared(y)) > SKIN * SKIN {
                    world(point, n, -c.penetration);
                }
            }
        }
    }
    out
}

// A sleeping body has a fixed world envelope. Reuse it to check the
// small set of possible supports and intruders without running narrow
// phase every render frame. Grid::near includes moving doors and glass.
pub(super) struct Sleep {
    base: Transform,
    centre: Vec3,
    half: Vec3,
    nearby: Vec<u32>,
    solids: Vec<Obstacle>,
    terrain: Vec<(Vec2, Option<(f32, Vec3)>)>,
    mesh: Option<avian3d::parry::shape::SharedShape>,
}

// Position and bounds alone miss a replaced collider (for example
// a solid panel replaced by its frame). Rebuilt identical boxes are
// common in replays, and do not count as a change of support.
#[derive(Clone)]
struct Obstacle {
    index: u32,
    pose: Transform,
    size: Vec3,
    shape: avian3d::parry::shape::SharedShape,
}

impl PartialEq for Obstacle {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index
            && self.pose == other.pose
            && self.size == other.size
            && (std::sync::Arc::ptr_eq(&self.shape.0, &other.shape.0)
                || self
                    .shape
                    .as_cuboid()
                    .zip(other.shape.as_cuboid())
                    .is_some_and(|(a, b)| a.half_extents == b.half_extents))
    }
}

impl Sleep {
    pub fn new(map: &Range, base: Transform, b: &RigBodies, shapes: &[Shape]) -> Self {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        let mut terrain = Vec::new();
        for s in shapes {
            for end in s.ends {
                let p = base.transform_point(b[s.link].at.transform_point(end));
                // Terrain can change in place without any change in
                // the solid index. Watch the same samples as contacts().
                if let Some(t) = &map.5.terrain {
                    terrain.push((p.xz(), t.sample(p.x, p.z)));
                }
                lo = lo.min(p - (s.radius + 0.01));
                hi = hi.max(p + (s.radius + 0.01));
            }
        }
        let centre = (hi + lo) * 0.5;
        let half = (hi - lo) * 0.5;
        let mut nearby = Vec::new();
        let solids = Self::obstacles(map, centre, half, &mut nearby).collect();
        Self {
            base,
            centre,
            half,
            nearby,
            solids,
            terrain,
            mesh: map
                .5
                .collision_trimesh
                .as_ref()
                .map(|m| m.shape_scaled().clone()),
        }
    }

    fn obstacles<'a>(
        map: &'a Range,
        centre: Vec3,
        half: Vec3,
        nearby: &'a mut Vec<u32>,
    ) -> impl Iterator<Item = Obstacle> + 'a {
        map.6
            .grid(&map.0)
            .near((centre - half).xz(), (centre + half).xz(), nearby);
        nearby.iter().filter_map(move |&i| {
            let s = &map.0[i as usize];
            if s.disabled {
                return None;
            }
            let r = Mat3::from_quat(s.pose.rotation);
            let extent = r.abs() * (s.size * 0.5);
            (s.pose.translation - centre)
                .abs()
                .cmple(half + extent)
                .all()
                .then(|| Obstacle {
                    index: i,
                    pose: s.pose,
                    size: s.size,
                    shape: s.collider.shape_scaled().clone(),
                })
        })
    }

    pub fn unchanged(&mut self, map: &Range, base: Transform) -> bool {
        let same_mesh = match (&self.mesh, &map.5.collision_trimesh) {
            (Some(old), Some(current)) => std::sync::Arc::ptr_eq(&old.0, &current.shape_scaled().0),
            (None, None) => true,
            _ => false,
        };
        base == self.base
            && same_mesh
            && match &map.5.terrain {
                Some(t) => {
                    !self.terrain.is_empty()
                        && self
                            .terrain
                            .iter()
                            .all(|&(at, sample)| t.sample(at.x, at.y) == sample)
                }
                None => self.terrain.is_empty(),
            }
            && Self::obstacles(map, self.centre, self.half, &mut self.nearby)
                .eq(self.solids.iter().cloned())
    }
}

// Keep one friction anchor per knee pad and sole. Stick to the original
// material point while it bears on the same plane. Let go as soon as
// the link rolls off it or lifts away. The other points slide normally.
#[derive(Default)]
pub(super) struct Plants([Option<Anchor>; COUNT]);

struct Anchor {
    origin: Vec3,
    local: Vec3,
    // A rolling pad keeps its footprint while the shin rotates.
    pad: Option<Vec3>,
    normal: Vec3,
}

impl Plants {
    pub fn release(&mut self, slipped: u32) {
        for (i, anchor) in self.0.iter_mut().enumerate() {
            if slipped & (1 << i) != 0 {
                *anchor = None;
            }
        }
    }

    pub fn update(&mut self, contacts: &mut [Contact], b: &RigBodies) {
        for j in THIGH {
            for i in [j + 1, j + 2] {
                let support = |c: &Contact| c.a == i && c.b == COUNT && c.normal.y > 0.5;
                let Some((index, c)) = contacts
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| support(c))
                    .min_by(|(_, x), (_, y)| x.gap.total_cmp(&y.gap))
                else {
                    self.0[i] = None;
                    continue;
                };
                let link = b[i].at;
                // The pad carries the bent knee. When the boot is free,
                // the shin can turn inside it. Applying all the shear at
                // the outer shell would brake the hinge even at zero
                // normal load. Keep the point of normal contact intact.
                // Keep the full tread lever through the initial skid
                // and rebound. Start rolling only when normal travel
                // fits within the 2 mm between planting and lift-off.
                let v = b[i].body.linear_velocity;
                let rolling = i == j + 1
                    && v.length() < 1.5
                    && (v.dot(c.normal).abs() * H < 0.002
                        || self.0[i].as_ref().is_some_and(|a| a.pad.is_some()))
                    && free_shin(b, contacts, i);
                let at = if rolling { link.translation } else { c.point };
                let plane = c.point - c.normal * (c.gap + SKIN);
                if let Some(anchor) = &self.0[i] {
                    let p = link.transform_point(anchor.local);
                    let drift = anchor.origin - p;
                    let surface = p + anchor.pad.unwrap_or_default();
                    // Do not pull back to a tread left on another face
                    // or turn a large positional error into a launch.
                    if anchor.pad.is_some() == rolling
                        && anchor.normal.dot(c.normal) > 0.995
                        && drift.length_squared() < 0.015 * 0.015
                        && (surface - plane).dot(c.normal).abs() < 0.006
                        && c.gap < 0.0031
                        // A new tread can be coplanar but too far
                        // away to support the original material point.
                        && contacts.iter().any(|q| {
                            support(q)
                                && q.gap < 0.0031
                                && q.normal.dot(anchor.normal) > 0.995
                                && surface.distance_squared(q.point) < 0.03 * 0.03
                        })
                    {
                        contacts[index].plant = Some((p, drift * (0.4 / H)));
                        continue;
                    }
                    self.0[i] = None;
                }
                if c.gap < 0.001 {
                    self.0[i] = Some(Anchor {
                        origin: at,
                        pad: rolling.then_some(c.point - at),
                        local: link.rotation.inverse() * (at - link.translation),
                        normal: c.normal,
                    });
                    contacts[index].plant = Some((at, Vec3::ZERO));
                }
            }
        }
    }
}

// Hands wrap the rifle at spawn and the stock is tucked into the
// shoulder. Ignore only overlapping pairs, until they first separate.
// A fixed timer can enable contact in the middle of a forearm.
pub(super) fn release(b: &RigBodies, shapes: &[Shape], mask: &mut u32) {
    if *mask == (1 << GUN) - 1 {
        return;
    }
    let mut free = (1 << GUN) - 1;
    for s in shapes.iter().filter(|s| s.link == GUN) {
        for z in shapes
            .iter()
            .filter(|z| z.link < GUN && *mask & (1 << z.link) == 0)
        {
            if separation(s, z, b).2 < 0. {
                free &= !(1 << z.link);
            }
        }
    }
    *mask |= free;
}

// Squared distance from a segment to a box is convex. Its derivative
// changes sign only at the minimum. Query that point as well as both
// caps when a long bone crosses an edge (steps, ramps and curbs).
fn closest_interior(a: Vec3, b: Vec3, extent: Vec3) -> Option<f32> {
    let d = b - a;
    let derivative = |p: Vec3| (p - p.clamp(-extent, extent)).dot(d);
    if derivative(a) >= 0. || derivative(b) <= 0. {
        return None;
    }
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..12 {
        let t = (lo + hi) * 0.5;
        if derivative(a + d * t) < 0. {
            lo = t;
        } else {
            hi = t;
        }
    }
    Some((lo + hi) * 0.5)
}
