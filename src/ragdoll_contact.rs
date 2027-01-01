//! Collision shapes live in the same link frames as the kit. No gameplay
//! colliders are added to the map or to the authoritative shot query.
use super::{rig::*, *};
use crate::skeleton as sk;
use avian3d::{collision::collider::contact_query::contact, prelude::Collider};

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
}

pub(super) fn shapes(b: &RigBodies) -> Vec<Shape> {
    let mut shapes = Vec::new();
    let mut add = |link, a: Vec3, z: Vec3, radius| {
        let capsule = if a == z {
            Collider::sphere(radius)
        } else {
            Collider::capsule_endpoints(radius, a, z)
        };
        shapes.push(Shape {
            link,
            ends: [a, z],
            radius,
            capsule,
        });
    };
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
    add(
        CHEST,
        vec3(-0.105, 0.24, -0.133),
        vec3(0.105, 0.24, -0.133),
        0.065,
    );
    add(CHEST, vec3(0., 0.22, 0.108), vec3(0., 0.4, 0.108), 0.105);
    add(
        SKULL,
        vec3(0., 0.622, -0.035) - neck(),
        vec3(0., 0.719, -0.03) - neck(),
        0.133,
    );
    let bones = sk::solve(&drivers(b, 1.));
    for (i, s) in SIDES.into_iter().enumerate() {
        let j = THIGH[i];
        let knee = b[j + 1].socket;
        add(j, knee * 0.16, knee * 0.93, 0.083);
        add(j + 1, vec3(0., 0., -0.013), b[j + 2].socket * 0.87, 0.068);
        // Heel and toe cap, including the sole outside the hit capsule.
        let boot = Quat::from_rotation_y(-s * 0.08);
        add(
            j + 2,
            boot * vec3(0., -0.021, 0.028),
            boot * vec3(0., -0.021, -0.158),
            0.045,
        );
        let j = ARM[i];
        add(j, Vec3::X * s * 0.06, Vec3::X * s * sk::UPPER_ARM, 0.072);
        add(j + 1, Vec3::ZERO, Vec3::X * s * sk::FOREARM, 0.058);
        let wrist = &b[j + 2];
        let local = |p| wrist.at.rotation.inverse() * (p - wrist.at.translation);
        let [index, pinky, middle] = [
            [sk::FINGER2_3_L, sk::FINGER5_3_L, sk::FINGER3_3_L],
            [sk::FINGER2_3_R, sk::FINGER5_3_R, sk::FINGER3_3_R],
        ][i];
        let tip = |k: usize| local(bones[k].transform_point(sk::BONES[k].tail - sk::BONES[k].head));
        add(j + 2, sk::forearm(s) * 0.03, tip(middle) * 0.78, 0.049);
        add(j + 2, tip(index), tip(pinky), 0.024);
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

fn collide(a: usize, z: usize, b: &RigBodies) -> bool {
    if a == z || b[a].parent == z || b[z].parent == a {
        return false;
    }
    // Shoulders and hips are sewn into the trunk. The upper ends of
    // thighs also meet the abdomen in a deep crouch.
    if (a == CHEST && THIGH.contains(&z)) || (z == CHEST && THIGH.contains(&a)) {
        return false;
    }
    true
}

const SKIN: f32 = 0.002;
const PREDICT: f32 = 0.065;

pub(super) fn contacts(
    b: &RigBodies,
    shapes: &[Shape],
    map: &Range,
    base: Transform,
    t: f32,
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
            if a == GUN && t < 0.16 {
                continue;
            }
            let other = b[z.link].at;
            if let Ok(Some(c)) = contact(
                &s.capsule,
                Vec3::ZERO,
                at.rotation,
                &z.capsule,
                other.translation - at.translation,
                other.rotation,
                PREDICT,
            ) {
                let normal = -(at.rotation * c.local_normal1);
                if c.penetration < -0.015
                    && (b[a].body.linear_velocity - b[z.link].body.linear_velocity).dot(normal) * H
                        > c.penetration + 0.012
                {
                    continue;
                }
                out.push(Contact {
                    a,
                    b: z.link,
                    normal,
                    point: at.transform_point(c.local_point1),
                    gap: -c.penetration - SKIN,
                    friction: 0.38,
                });
            }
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
            Joint::Ankle | Joint::Knee => 2.4,
            _ if a == GUN => 0.58,
            _ => 0.82,
        };
        let mut world = |point: Vec3, normal: Vec3, gap: f32| {
            if gap > 0.008
                && b[a]
                    .body
                    .velocity_at_point(inv * (point - base.translation) - b[a].centre())
                    .dot(inv * normal)
                    * H
                    > -gap + 0.006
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
        let mut obstacle = |collider: &Collider, pose: Transform| {
            let Ok(Some(c)) = contact(
                &s.capsule,
                Vec3::ZERO,
                world_at.rotation,
                collider,
                pose.translation - world_at.translation,
                pose.rotation,
                PREDICT,
            ) else {
                return;
            };
            let n = -(world_at.rotation * c.local_normal1);
            let hit = world_at.transform_point(c.local_point1);
            world(hit, n, -c.penetration);
            let far = if x.distance_squared(hit) > y.distance_squared(hit) {
                x
            } else {
                y
            };
            let (on, inside) = collider.project_point(pose.translation, pose.rotation, far, false);
            let dist = far.distance(on);
            if !inside && dist < margin && dist > 1e-5 {
                let normal = (far - on) / dist;
                world(far - normal * s.radius, normal, dist - s.radius);
            }
        };
        for &idx in &nearby {
            let solid = &map.0[idx as usize];
            if !solid.disabled {
                obstacle(&solid.collider, solid.pose);
            }
        }
        if let Some(mesh) = &map.5.collision_trimesh {
            obstacle(mesh, Transform::IDENTITY);
        }
    }
    out
}
